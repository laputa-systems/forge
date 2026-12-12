use iced_x86::{Decoder, DecoderOptions, FlowControl, Mnemonic, OpKind, Register};
use object::{Architecture, BinaryFormat, Object, ObjectKind, ObjectSection, ObjectSymbol,
    Relocation, RelocationFlags, RelocationTarget, SectionIndex, SymbolKind, elf,
    read::archive::ArchiveFile};
use std::collections::{BTreeMap, BTreeSet};

mod probestack;

type Result<T> = std::result::Result<T, String>;
type Node = (usize, usize, u64);
type Names = BTreeMap<Vec<u8>, BTreeSet<Node>>;

struct Member<'a> {
    name: &'a [u8],
    file: object::File<'a>,
}
struct Audit<'a> {
    members: Vec<Member<'a>>,
    definitions: Names,
    index: BTreeMap<Vec<u8>, BTreeSet<usize>>,
    functions: BTreeMap<Node, u64>,
    active: Vec<Node>,
    visited: BTreeSet<Node>,
}

fn label(n: &[u8]) -> String { String::from_utf8_lossy(n).into_owned() }
fn err(e: impl std::fmt::Display) -> String { e.to_string() }
fn target(base: u64, delta: i64) -> Result<u64> {
    base.checked_add_signed(delta).ok_or_else(|| "target address overflow".into())
}

impl<'a> Audit<'a> {
    fn read(bytes: &'a [u8]) -> Result<Self> {
        let a = ArchiveFile::parse(bytes).map_err(err)?;
        if a.is_thin() { return Err("thin archive unsupported".into()); }
        let mut s = Self { members: vec![], definitions: BTreeMap::new(),
            index: BTreeMap::new(), functions: BTreeMap::new(),
            active: vec![], visited: BTreeSet::new() };
        let mut offsets = BTreeMap::new();
        for m in a.members() {
            let m = m.map_err(err)?;
            let body = m.data(bytes).map_err(err)?;
            // Rust metadata members can be wrapper ELFs or raw rustc metadata.
            // Wrapper ELFs are accepted only after checking they contain no executable sections.
            if m.name() == b"lib.rmeta" && !body.starts_with(b"\x7fELF") && body.starts_with(b"rust\0\0\0") {
                continue;
            }
            let file = object::File::parse(body).map_err(|e| format!("{}: {e}", label(m.name())))?;
            if file.format() != BinaryFormat::Elf || file.kind() != ObjectKind::Relocatable ||
                file.architecture() != Architecture::X86_64 || !file.is_little_endian() {
                return Err(format!("{}: not a little-endian x86-64 ELF object", label(m.name())));
            }
            if file.comdats().next().is_some() {
                return Err(format!("{}: COMDAT groups unsupported", label(m.name())));
            }
            if matches!(m.name(), b"lib.rmeta" | b"lib.rmeta-link") {
                if file.sections().any(|sec| matches!(sec.flags(), object::SectionFlags::Elf { sh_flags } if sh_flags & u64::from(elf::SHF_EXECINSTR) != 0)) {
                    return Err("rustc metadata wrapper contains executable section".into());
                }
            }
            let i = s.members.len();
            offsets.insert(m.file_range().0, i);
            for sym in file.symbols() {
                if sym.is_undefined() { continue; }
                let name = sym.name_bytes().map_err(err)?;
                if name.is_empty() { continue; }
                let node = (i, sym.section_index().map_or(usize::MAX, |sec| sec.0), sym.address());
                if sym.is_global() || sym.is_weak() {
                    s.definitions.entry(name.to_vec()).or_default().insert(node);
                }
                if sym.kind() == SymbolKind::Text && sym.size() != 0 {
                    let old = s.functions.insert(node, sym.size());
                    if old.is_some_and(|size| size != sym.size()) {
                        return Err(format!("{}: aliases disagree on size", label(name)));
                    }
                }
            }
            s.members.push(Member { name:m.name(), file });
        }
        for sym in a.symbols().map_err(err)?.ok_or("missing archive symbol index")? {
            let sym = sym.map_err(err)?;
            let m = a.member(sym.offset()).map_err(err)?;
            if let Some(i) = offsets.get(&m.file_range().0) {
                s.index.entry(sym.name().to_vec()).or_default().insert(*i);
            }
        }
        Ok(s)
    }
    fn resolve(&self, name: &[u8]) -> Result<Node> {
        let defs = self.definitions.get(name).ok_or_else(|| format!("unresolved {}",label(name)))?;
        if defs.len() != 1 { return Err(format!("ambiguous {}: {defs:?}",label(name))); }
        let n = *defs.first().unwrap();
        let ix = self.index.get(name).ok_or_else(|| format!("not indexed: {}",label(name)))?;
        if ix.len() != 1 || !ix.contains(&n.0) { return Err(format!("archive index does not uniquely resolve {}",label(name))); }
        Ok(n)
    }
    fn reloc_target(&self, i: usize, r: &Relocation, next: u64, field: u64) -> Result<Node> {
        if r.size() != 32 || !matches!(r.flags(), RelocationFlags::Elf { r_type: elf::R_X86_64_PC32 | elf::R_X86_64_PLT32 })
            || r.has_implicit_addend() {
            return Err("unsupported control-transfer relocation".into());
        }
        let f = &self.members[i].file;
        let n = match r.target() {
            RelocationTarget::Symbol(j) => {
                let sym = f.symbol_by_index(j).map_err(err)?;
                if sym.is_local() && !sym.is_undefined() {
                    (i,sym.section_index().ok_or("local branch symbol has no section")?.0,sym.address())
                } else {
                    self.resolve(sym.name_bytes().map_err(err)?)?
                }
            }
            RelocationTarget::Section(j) => (i,j.0,f.section_by_index(j).map_err(err)?.address()),
            _ => return Err("unsupported branch relocation target".into()),
        };
        Ok((n.0,n.1,target(n.2,r.addend().checked_add((next - field) as i64).ok_or("relocation overflow")?)?))
    }
    fn got_target(&self, i: usize, r: &Relocation) -> Result<Node> {
        if r.size() != 32 || r.has_implicit_addend() || r.addend() != -4 ||
            !matches!(r.flags(), RelocationFlags::Elf { r_type: elf::R_X86_64_GOTPCREL }) {
            return Err("unsupported GOT control-transfer relocation".into());
        }
        let RelocationTarget::Symbol(index) = r.target() else {
            return Err("GOT control transfer must name a symbol".into());
        };
        let sym = self.members[i].file.symbol_by_index(index).map_err(err)?;
        if sym.is_weak() && sym.is_undefined() {
            return Err("undefined weak GOT control transfer".into());
        }
        if sym.is_local() && !sym.is_undefined() {
            return Ok((i, sym.section_index().ok_or("local GOT symbol without section")?.0, sym.address()));
        }
        self.resolve(sym.name_bytes().map_err(err)?)
    }
    fn describe(&self, n: Node) -> String {
        format!("{}[{}]:sec{}+{:#x}",label(self.members[n.0].name),n.0,n.1,n.2)
    }
    fn walk(&mut self, n: Node) -> Result<()> {
        if self.visited.contains(&n) { return Ok(()); }
        if let Some(start) = self.active.iter().position(|&p| p == n) {
            return Err(format!("cycle: {}",self.active[start..].iter().chain(std::iter::once(&n)).map(|&p| self.describe(p)).collect::<Vec<_>>().join(" -> ")));
        }
        if self.active.len() >= 1024 { return Err("excessive graph depth".into()); }
        self.active.push(n);
        let edges = self.edges(n).map_err(|e| format!("{}: {e}",self.describe(n)))?;
        for (ip,dest) in edges {
            self.walk(dest).map_err(|e| format!("{} at {ip:#x}: {e}",self.describe(n)))?;
        }
        self.active.pop();
        self.visited.insert(n);
        Ok(())
    }
    fn edges(&self, n: Node) -> Result<Vec<(u64,Node)>> {
        let (i,sec,start) = n;
        let size = *self.functions.get(&n).ok_or("branch target is not a sized function entry or alias")?;
        let end = start.checked_add(size).ok_or("address overflow")?;
        let section = self.members[i].file.section_by_index(SectionIndex(sec)).map_err(err)?;
        if !matches!(section.flags(), object::SectionFlags::Elf { sh_flags } if sh_flags & u64::from(elf::SHF_EXECINSTR) != 0) {
            return Err("function is not in an executable section".into());
        }
        for (&other,&len) in self.functions.range((i,sec,0)..(i,sec,end)) {
            if n != other && other.2.checked_add(len).ok_or("address overflow")? > start {
                return Err("overlapping function bounds".into());
            }
        }
        let data = section.data().map_err(err)?;
        let base = section.address();
        let end_idx = end.checked_sub(base).ok_or("bad section end")? as usize;
        if end_idx > data.len() { return Err("function extends beyond section".into()); }
        let mut rel = BTreeMap::new();
        for (off,r) in section.relocations() {
            let at = base.checked_add(off).ok_or("relocation offset overflow")?;
            if at >= start.saturating_sub(7) && at < end && rel.insert(at,r).is_some() {
                return Err("multiple relocations at one offset".into());
            }
        }
        let mut todo = vec![start];
        let mut decoded = BTreeMap::new();
        let mut edges = vec![];
        while let Some(ip) = todo.pop() {
            if decoded.contains_key(&ip) { continue; }
            if ip < start || ip >= end { return Err(format!("control escapes function at {ip:#x}")); }
            let mut decoder = Decoder::with_ip(64, &data[(ip-base) as usize..end_idx],ip,DecoderOptions::NONE);
            let insn = decoder.decode();
            if insn.is_invalid() { return Err(format!("invalid decode at {ip:#x}")); }
            let next = insn.next_ip();
            if decoded.range(..next).next_back().is_some_and(|(_, &stop)| stop > ip) {
                return Err("branch enters middle of instruction".into());
            }
            decoded.insert(ip,next);
            let field = decoder.get_constant_offsets(&insn);
            let fc = insn.flow_control();
            let direct = matches!(fc,FlowControl::Call|FlowControl::UnconditionalBranch|FlowControl::ConditionalBranch);
            // A non-relaxing x86-64 GOTPCREL on an exact RIP-memory call/jump
            // names a symbolic pointer slot. Decode only these unprefixed forms.
            let got_transfer = insn.op0_kind() == OpKind::Memory
                && insn.memory_base() == Register::RIP
                && matches!((fc, &data[(ip-base) as usize..(next-base) as usize]),
                    (FlowControl::IndirectCall, [0xff, 0x15, _, _, _, _])
                    | (FlowControl::IndirectBranch, [0xff, 0x25, _, _, _, _]));
            let mut relocated = None;
            for (&off,r) in rel.range(ip.saturating_sub(7)..next) {
                // Only ordinary x86-64 ELF types of known width are modeled, and
                // relocations may patch only an entire decoded operand field.
                let width = match r.flags() {
                    RelocationFlags::Elf { r_type: elf::R_X86_64_PC32 | elf::R_X86_64_PLT32 | elf::R_X86_64_32 | elf::R_X86_64_32S | elf::R_X86_64_GOTPCREL | elf::R_X86_64_GOTPCRELX | elf::R_X86_64_REX_GOTPCRELX } => 4,
                    RelocationFlags::Elf { r_type: elf::R_X86_64_64 } => 8,
                    _ => { return Err(format!("unknown relocation at {off:#x}")); }
                };
                if off + width <= ip { continue; }
                let immediate = off == ip + field.immediate_offset() as u64 && width == field.immediate_size() as u64;
                let displacement = off == ip + field.displacement_offset() as u64 && width == field.displacement_size() as u64;
                if direct && immediate {
                    relocated = Some(self.reloc_target(i,r,next,off)?);
                } else if got_transfer && displacement && off == ip + 2 {
                    relocated = Some(self.got_target(i,r)?);
                } else if direct || got_transfer || !(immediate || displacement) {
                    return Err(format!("relocation overlaps instruction at {ip:#x}"));
                } else if matches!(r.flags(),RelocationFlags::Elf { r_type: elf::R_X86_64_GOTPCRELX | elf::R_X86_64_REX_GOTPCRELX }) {
                    return Err("opcode-relaxing relocation not modeled".into());
                }
            }
            match fc {
                FlowControl::Next => todo.push(next),
                FlowControl::Return if insn.mnemonic() == Mnemonic::Ret => (),
                FlowControl::Exception if insn.mnemonic() == Mnemonic::Ud2 => (),
                FlowControl::Call|FlowControl::UnconditionalBranch|FlowControl::ConditionalBranch => {
                    if insn.op0_kind() != OpKind::NearBranch64 { return Err("non-near transfer".into()); }
                    let dst = relocated.unwrap_or((i,sec,insn.near_branch_target()));
                    if matches!(fc,FlowControl::Call|FlowControl::ConditionalBranch) { todo.push(next); }
                    if fc != FlowControl::Call && dst.0 == i && dst.1 == sec &&
                        ((dst.2 > start && dst.2 < end) || (dst.2 == start && fc == FlowControl::ConditionalBranch)) {
                        todo.push(dst.2);
                    } else if fc != FlowControl::ConditionalBranch {
                        edges.push((ip,dst));
                    } else {
                        return Err(format!("conditional branch escapes function at {ip:#x}"));
                    }
                }
                FlowControl::IndirectCall|FlowControl::IndirectBranch if got_transfer => {
                    let dst = relocated.ok_or("RIP-memory control transfer lacks a proven GOT relocation")?;
                    if fc == FlowControl::IndirectCall { todo.push(next); }
                    edges.push((ip,dst));
                }
                _ => return Err(format!("unsupported control flow {fc:?} at {ip:#x}")),
            }
        }
        Ok(edges)
    }
}

fn run() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next().ok_or("usage: forge-native-audit ARCHIVE [--pinned-nov9-probestack] ROOT...")?;
    let bytes = std::fs::read(path).map_err(err)?;
    let mut audit = Audit::read(&bytes)?;
    let mut args = args.peekable();
    let pinned = args.next_if_eq(&"--pinned-nov9-probestack").is_some();
    let roots: BTreeSet<_> = args.collect();
    if roots.is_empty() { return Err("a nonempty explicit root list is required".into()); }
    if pinned {
        let n = audit.resolve(probestack::SYMBOL)?;
        probestack::verify(&audit.members[n.0].file, n)
            .map_err(|e| format!("{}: {e}", audit.describe(n)))?;
        audit.walk(n)?;
    }
    for name in &roots {
        let n = audit.resolve(name.as_encoded_bytes())?;
        audit.walk(n).map_err(|e| format!("{}: {e}",name.to_string_lossy()))?;
    }
    if pinned { println!("pinned Nov 9 probestack: exact standalone native member and FDE verified"); }
    println!("archive-internal audit only: {} roots, {} reachable native functions; final provider not verified", roots.len(), audit.visited.len());
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("native archive audit refused: {e}");
        std::process::exit(1);
    }
}
