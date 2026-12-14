//! Sections and symbols of ELF (32/64-bit) and Mach-O (64-bit) files, read
//! directly: what `forge size` measures.

use std::borrow::Cow;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionKind {
    Code,
    ReadOnly,
    Data,
    Bss,
    Debug,
    Other,
}

impl SectionKind {
    pub fn name(self) -> &'static str {
        match self {
            SectionKind::Code => "code",
            SectionKind::ReadOnly => "rodata",
            SectionKind::Data => "data",
            SectionKind::Bss => "bss",
            SectionKind::Debug => "debug",
            SectionKind::Other => "other",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Section {
    pub name: String,
    pub size: u64,
    pub kind: SectionKind,
}

#[derive(Debug, Clone)]
pub struct Symbol {
    /// The name as stored (mangled).
    pub name: String,
    pub size: u64,
    /// Index into [`Binary::sections`].
    pub section: usize,
}

#[derive(Debug, Clone)]
pub struct Binary {
    /// `ELF 64-bit`, `Mach-O 64-bit`...
    pub format: String,
    pub arch: String,
    pub file_size: u64,
    pub sections: Vec<Section>,
    pub symbols: Vec<Symbol>,
    /// Why there are no symbols, when there are none.
    pub note: Option<String>,
}

pub fn parse(data: &[u8]) -> Result<Binary, String> {
    let mut bin = if data.starts_with(b"\x7fELF") {
        elf(data)
    } else if data.len() >= 4 && matches!(u32::from_le_bytes(data[..4].try_into().unwrap()), 0xfeed_facf | 0xfeed_face) {
        macho(data)
    } else if data.len() >= 4 && matches!(u32::from_be_bytes(data[..4].try_into().unwrap()), 0xcafe_babe | 0xcafe_babf) {
        fat_macho(data)
    } else {
        Err("not an ELF or Mach-O file".to_string())
    }?;
    bin.file_size = data.len() as u64;
    if bin.symbols.is_empty() && bin.note.is_none() {
        bin.note = Some("no symbol table (stripped?)".into());
    }
    Ok(bin)
}

fn out_of_range() -> String {
    "offset out of range (malformed file)".to_string()
}

/// `a + b`, or an error: offsets and sizes come from the file.
fn add(a: u64, b: u64) -> Result<u64, String> {
    a.checked_add(b).ok_or_else(out_of_range)
}

/// `a * b`, or an error.
fn mul(a: u64, b: u64) -> Result<u64, String> {
    a.checked_mul(b).ok_or_else(out_of_range)
}

/// Bounds-checked little/big-endian reads.
#[derive(Clone, Copy)]
struct Reader<'a> {
    d: &'a [u8],
    be: bool,
}

impl<'a> Reader<'a> {
    fn bytes(&self, off: u64, len: u64) -> Result<&'a [u8], String> {
        let end = add(off, len)?;
        let range = usize::try_from(off).ok().zip(usize::try_from(end).ok());
        range
            .and_then(|(s, e)| self.d.get(s..e))
            .ok_or_else(|| format!("truncated file (needs {end} bytes, has {})", self.d.len()))
    }
    /// The `len` bytes at `off`, as a reader of their own: what is read
    /// through it stays within them.
    fn sub(&self, off: u64, len: u64) -> Result<Reader<'a>, String> {
        Ok(Reader { d: self.bytes(off, len)?, be: self.be })
    }
    fn u8(&self, off: u64) -> Result<u8, String> {
        Ok(self.bytes(off, 1)?[0])
    }
    fn u16(&self, off: u64) -> Result<u16, String> {
        let b: [u8; 2] = self.bytes(off, 2)?.try_into().unwrap();
        Ok(if self.be { u16::from_be_bytes(b) } else { u16::from_le_bytes(b) })
    }
    fn u32(&self, off: u64) -> Result<u32, String> {
        let b: [u8; 4] = self.bytes(off, 4)?.try_into().unwrap();
        Ok(if self.be { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) })
    }
    fn u64(&self, off: u64) -> Result<u64, String> {
        let b: [u8; 8] = self.bytes(off, 8)?.try_into().unwrap();
        Ok(if self.be { u64::from_be_bytes(b) } else { u64::from_le_bytes(b) })
    }
    /// A string table of `len` bytes at `off`; empty when it is not in the
    /// file (its names are then empty, as with no table).
    fn strtab(&self, off: u64, len: u64) -> StrTab<'a> {
        StrTab(self.bytes(off, len).unwrap_or_default())
    }
}

/// A string table: a name is read within it, never past its end.
#[derive(Clone, Copy, Default)]
struct StrTab<'a>(&'a [u8]);

impl<'a> StrTab<'a> {
    /// The NUL-terminated string at `off` (empty when out of range; cut at
    /// the table's end).
    fn get(&self, off: u64) -> Cow<'a, str> {
        let Some(rest) = usize::try_from(off).ok().and_then(|o| self.0.get(o..)) else { return Cow::Borrowed("") };
        let end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
        String::from_utf8_lossy(&rest[..end])
    }
}

/// Symbols without a size of their own: each extends to the next symbol of
/// its section, or to the section's end. Aliases (same address) keep one
/// entry. A symbol outside its section (a Mach-O executable's
/// `__mh_execute_header` sits at the image base, before `__text`) is not in
/// it and gets no size.
fn sizes_from_addresses(mut syms: Vec<(String, u64, usize)>, section_range: impl Fn(usize) -> Option<(u64, u64)>) -> Vec<Symbol> {
    syms.sort_by_key(|s| (s.2, s.1, prefer(&s.0)));
    syms.dedup_by(|b, a| a.2 == b.2 && a.1 == b.1);
    syms.retain(|s| section_range(s.2).is_some_and(|(start, end)| (start..end).contains(&s.1)));
    let mut out = Vec::with_capacity(syms.len());
    for i in 0..syms.len() {
        let (name, addr, sec) = &syms[i];
        let end = match syms.get(i + 1) {
            Some(next) if next.2 == *sec => next.1,
            _ => match section_range(*sec) {
                Some((_, e)) => e,
                None => continue,
            },
        };
        if end > *addr {
            out.push(Symbol { name: name.clone(), size: end - addr, section: *sec });
        }
    }
    out
}

/// Among aliases, the Rust name first, then any named one.
fn prefer(name: &str) -> u8 {
    if name.starts_with("_ZN") || name.starts_with("__ZN") || name.starts_with("_R") || name.starts_with("__R") {
        0
    } else if name.starts_with("ltmp") || name.starts_with(".L") || name.starts_with("l_") {
        2
    } else {
        1
    }
}

/// Symbols with a size of their own: aliases (same section and address)
/// keep one entry.
fn dedup_sized(mut syms: Vec<(String, u64, usize, u64)>) -> Vec<Symbol> {
    syms.retain(|s| s.3 > 0);
    syms.sort_by_key(|s| (s.2, s.1, prefer(&s.0)));
    syms.dedup_by(|b, a| a.2 == b.2 && a.1 == b.1);
    syms.into_iter().map(|(name, _, section, size)| Symbol { name, size, section }).collect()
}

// ------------------------------------------------------------------- ELF

fn elf_machine(m: u16) -> String {
    match m {
        3 => "x86".into(),
        8 => "mips".into(),
        20 => "powerpc".into(),
        21 => "powerpc64".into(),
        40 => "arm".into(),
        62 => "x86_64".into(),
        183 => "aarch64".into(),
        243 => "riscv".into(),
        258 => "loongarch".into(),
        m => format!("machine {m}"),
    }
}

fn elf(data: &[u8]) -> Result<Binary, String> {
    // SHT_SYMTAB_SHNDX: the extended section indexes of a symbol table.
    const SHT_SYMTAB_SHNDX: u32 = 18;
    let class = *data.get(4).ok_or("truncated ELF header")?;
    let be = match data.get(5) {
        Some(1) => false,
        Some(2) => true,
        _ => return Err("ELF: unknown byte order".into()),
    };
    let r = Reader { d: data, be };
    let is64 = match class {
        1 => false,
        2 => true,
        _ => return Err("ELF: unknown class".into()),
    };
    let machine = r.u16(18)?;
    let (shoff, shentsize, mut shnum, mut shstrndx) = if is64 {
        (r.u64(0x28)?, r.u16(0x3a)? as u64, r.u16(0x3c)? as u64, r.u16(0x3e)? as u64)
    } else {
        (r.u32(0x20)? as u64, r.u16(0x2e)? as u64, r.u16(0x30)? as u64, r.u16(0x32)? as u64)
    };
    if shoff == 0 {
        return Err("ELF: no section headers".into());
    }
    // The fields read below end at 0x40 (64-bit) or 0x28 (32-bit).
    if shentsize < if is64 { 0x40 } else { 0x28 } {
        return Err("ELF: bad section header size".into());
    }
    struct Sh {
        name: u32,
        ty: u32,
        flags: u64,
        offset: u64,
        size: u64,
        link: u32,
        entsize: u64,
    }
    let sh = |i: u64| -> Result<Sh, String> {
        let h = r.sub(add(shoff, mul(i, shentsize)?)?, shentsize)?;
        Ok(if is64 {
            Sh { name: h.u32(0)?, ty: h.u32(4)?, flags: h.u64(8)?, offset: h.u64(0x18)?, size: h.u64(0x20)?, link: h.u32(0x28)?, entsize: h.u64(0x38)? }
        } else {
            Sh {
                name: h.u32(0)?,
                ty: h.u32(4)?,
                flags: h.u32(8)? as u64,
                offset: h.u32(0x10)? as u64,
                size: h.u32(0x14)? as u64,
                link: h.u32(0x18)?,
                entsize: h.u32(0x24)? as u64,
            }
        })
    };
    // Extended numbering: the real counts are in section header 0.
    if shnum == 0 {
        shnum = sh(0)?.size;
    }
    if shstrndx == 0xffff {
        shstrndx = sh(0)?.link as u64;
    }
    if shnum > 1 << 20 {
        return Err("ELF: too many sections".into());
    }
    let headers: Vec<Sh> = (0..shnum).map(sh).collect::<Result<_, _>>()?;
    let table_of = |i: u64| usize::try_from(i).ok().and_then(|i| headers.get(i)).map_or_else(StrTab::default, |h| r.strtab(h.offset, h.size));
    let shstrtab = table_of(shstrndx);
    // Section indexes (ELF's) → ours; SHT_NULL is skipped.
    let mut map = vec![usize::MAX; headers.len()];
    let mut sections = Vec::new();
    for (i, h) in headers.iter().enumerate() {
        if h.ty == 0 {
            continue;
        }
        let name = shstrtab.get(h.name as u64).into_owned();
        const SHF_WRITE: u64 = 1;
        const SHF_ALLOC: u64 = 2;
        const SHF_EXECINSTR: u64 = 4;
        let kind = if name.starts_with(".debug") || name.starts_with(".zdebug") {
            SectionKind::Debug
        } else if h.ty == 8 {
            SectionKind::Bss
        } else if h.flags & SHF_EXECINSTR != 0 {
            SectionKind::Code
        } else if h.flags & SHF_ALLOC != 0 && h.flags & SHF_WRITE != 0 {
            SectionKind::Data
        } else if h.flags & SHF_ALLOC != 0 {
            SectionKind::ReadOnly
        } else {
            SectionKind::Other
        };
        map[i] = sections.len();
        sections.push(Section { name, size: h.size, kind });
    }
    // The full symbol table, or the dynamic one of a stripped file.
    let symtab = headers.iter().position(|h| h.ty == 2).or_else(|| headers.iter().position(|h| h.ty == 11));
    let mut syms = Vec::new();
    if let Some(sti) = symtab {
        let st = &headers[sti];
        let strtab = table_of(st.link as u64);
        let min = if is64 { 24 } else { 16 };
        let ent = if st.entsize != 0 { st.entsize } else { min };
        if ent < min {
            return Err("ELF: bad symbol size".into());
        }
        let table = r.sub(st.offset, st.size)?;
        // SHN_XINDEX: a symbol whose section index is 0xffff has the real one,
        // a u32 per symbol in symbol order, in the SHT_SYMTAB_SHNDX section
        // linked to this table (`.symtab_shndx` or `.dynsym_shndx`). Without
        // it (or past its end) such a symbol names no section we can place
        // it in, and is dropped.
        let xindex = headers
            .iter()
            .find(|h| h.ty == SHT_SYMTAB_SHNDX && h.link as usize == sti)
            .and_then(|x| r.sub(x.offset, x.size).ok());
        for i in 1..st.size / ent {
            let e = table.sub(mul(i, ent)?, ent)?;
            let (name, info, shndx, value, size) = if is64 {
                (e.u32(0)?, e.u8(4)?, e.u16(6)? as u64, e.u64(8)?, e.u64(16)?)
            } else {
                (e.u32(0)?, e.u8(12)?, e.u16(14)? as u64, e.u32(4)? as u64, e.u32(8)? as u64)
            };
            let shndx = match shndx {
                // The real index. It is 0xff00 or more when it did not fit
                // in `st_shndx`: the reserved values are only reserved there.
                0xffff => match xindex.and_then(|x| x.u32(mul(i, 4).ok()?).ok()) {
                    Some(n) => u64::from(n),
                    None => continue,
                },
                // Absolute, common or processor-specific.
                0xff00.. => continue,
                n => n,
            };
            // Undefined.
            if shndx == 0 {
                continue;
            }
            let ty = info & 0xf;
            // Functions, objects and TLS objects defined in a section.
            // STT_GNU_IFUNC (10, the first OS-specific type, STT_LOOS) is a
            // function too: glibc's indirect functions (`memcpy`, `strlen`,
            // ...) are IFUNCs.
            if !matches!(ty, 1 | 2 | 6 | 10) {
                continue;
            }
            let Some(&sec) = map.get(shndx as usize).filter(|&&s| s != usize::MAX) else { continue };
            let name = strtab.get(name as u64);
            if name.is_empty() {
                continue;
            }
            syms.push((name.into_owned(), value, sec, size));
        }
    }
    Ok(Binary {
        format: format!("ELF {}-bit {}", if is64 { 64 } else { 32 }, if be { "MSB" } else { "LSB" }),
        arch: elf_machine(machine),
        file_size: 0,
        sections,
        symbols: dedup_sized(syms),
        note: None,
    })
}

// ---------------------------------------------------------------- Mach-O

fn macho_cpu(cpu: u32) -> String {
    match cpu {
        0x0100_000c => "arm64".into(),
        0x0200_000c => "arm64_32".into(),
        0x0100_0007 => "x86_64".into(),
        7 => "i386".into(),
        12 => "arm".into(),
        c => format!("cpu {c:#x}"),
    }
}

fn fat_macho(data: &[u8]) -> Result<Binary, String> {
    let r = Reader { d: data, be: true };
    let wide = r.u32(0)? == 0xcafe_babf;
    let n = r.u32(4)?;
    let entry = if wide { 32 } else { 20 };
    // The slice of this machine's architecture, or the first.
    let host: u32 = if cfg!(target_arch = "aarch64") { 0x0100_000c } else { 0x0100_0007 };
    let mut chosen = None;
    for i in 0..n.min(64) as u64 {
        let a = r.sub(8 + i * entry, entry)?;
        let cpu = a.u32(0)?;
        let (offset, size) = if wide { (a.u64(8)?, a.u64(16)?) } else { (a.u32(8)? as u64, a.u32(12)? as u64) };
        if chosen.is_none() || cpu == host {
            chosen = Some((offset, size));
        }
    }
    let (off, size) = chosen.ok_or("universal binary without architectures")?;
    // The architecture's slice only: what it says is relative to its start,
    // and nothing in it may point past its end.
    let mut bin = macho(r.bytes(off, size)?)?;
    bin.format = "Mach-O universal (64-bit slice)".into();
    Ok(bin)
}

fn macho(data: &[u8]) -> Result<Binary, String> {
    let r = Reader { d: data, be: false };
    let magic = r.u32(0)?;
    if magic == 0xfeed_face {
        return Err("32-bit Mach-O files are not supported".into());
    }
    if magic != 0xfeed_facf {
        return Err("Mach-O: bad magic".into());
    }
    let cpu = r.u32(4)?;
    let filetype = r.u32(12)?;
    let ncmds = r.u32(16)?;
    let sizeofcmds = r.u32(20)? as u64;
    // Every load command lies within `sizeofcmds`, each within its `cmdsize`.
    let cmds = r.sub(32, sizeofcmds)?;
    let mut off = 0u64;
    let mut sections: Vec<Section> = Vec::new();
    let mut sect_range: Vec<(u64, u64)> = Vec::new();
    let mut symtab = None;
    let mut linkedit = None;
    for _ in 0..ncmds {
        let cmd = cmds.u32(off)?;
        let size = cmds.u32(add(off, 4)?)? as u64;
        if size < 8 {
            return Err("Mach-O: bad load command".into());
        }
        let c = cmds.sub(off, size)?;
        match cmd {
            0x19 => {
                let segname = String::from_utf8_lossy(c.bytes(8, 16)?).trim_end_matches('\0').to_string();
                let nsects = c.u32(64)? as u64;
                if segname == "__LINKEDIT" {
                    linkedit = Some(c.u64(48)?);
                }
                for s in 0..nsects {
                    let sc = c.sub(add(72, mul(s, 80)?)?, 80)?;
                    let sect = String::from_utf8_lossy(sc.bytes(0, 16)?).trim_end_matches('\0').to_string();
                    let seg = String::from_utf8_lossy(sc.bytes(16, 16)?).trim_end_matches('\0').to_string();
                    let addr = sc.u64(32)?;
                    let size = sc.u64(40)?;
                    let flags = sc.u32(64)?;
                    let kind = if seg == "__DWARF" {
                        SectionKind::Debug
                    } else if matches!(flags & 0xff, 0x1 | 0xc | 0x12) {
                        SectionKind::Bss
                    } else if flags & 0x8000_0400 != 0 {
                        SectionKind::Code
                    } else if seg.starts_with("__DATA") {
                        SectionKind::Data
                    } else if seg == "__TEXT" || seg.is_empty() && sect.starts_with("__const") {
                        SectionKind::ReadOnly
                    } else {
                        SectionKind::Other
                    };
                    // Objects (MH_OBJECT) put every section in one unnamed segment.
                    let name = if seg.is_empty() { sect } else { format!("{seg},{sect}") };
                    sections.push(Section { name, size, kind });
                    sect_range.push((addr, addr.saturating_add(size)));
                }
            }
            0x2 => symtab = Some((c.u32(8)? as u64, c.u32(12)? as u64, c.u32(16)? as u64, c.u32(20)? as u64)),
            _ => {}
        }
        off = add(off, size)?;
    }
    if let Some(size) = linkedit.filter(|&s| s > 0) {
        // Not a section, but often a large part of an executable.
        sections.push(Section { name: "__LINKEDIT".into(), size, kind: SectionKind::Other });
    }
    let mut syms = Vec::new();
    if let Some((symoff, nsyms, stroff, strsize)) = symtab {
        let table = r.sub(symoff, mul(nsyms, 16)?)?;
        let strtab = r.strtab(stroff, strsize);
        for i in 0..nsyms {
            let e = table.sub(i * 16, 16)?;
            let strx = e.u32(0)? as u64;
            let ty = e.u8(4)?;
            let sect = e.u8(5)? as usize;
            let value = e.u64(8)?;
            // Defined in a section (N_SECT), not a debugging (stab) entry.
            if ty & 0xe0 != 0 || ty & 0x0e != 0x0e || sect == 0 || sect > sect_range.len() {
                continue;
            }
            let name = strtab.get(strx);
            if name.is_empty() {
                continue;
            }
            syms.push((name.into_owned(), value, sect - 1));
        }
    }
    let symbols = sizes_from_addresses(syms, |s| sect_range.get(s).copied());
    let kind = match filetype {
        1 => "object",
        2 => "executable",
        6 => "dylib",
        8 => "bundle",
        _ => "file",
    };
    Ok(Binary { format: format!("Mach-O 64-bit {kind}"), arch: macho_cpu(cpu), file_size: 0, sections, symbols, note: None })
}
