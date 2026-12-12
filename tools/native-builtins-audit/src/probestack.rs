use crate::{Node, Result, err, label};
use object::{Object, ObjectSection, ObjectSymbol, RelocationFlags, RelocationTarget, SymbolKind, elf};
use std::collections::BTreeSet;

pub(crate) const SYMBOL: &[u8] = b"_RNvCs6aSJSQt6MQz_7___rustc17___rust_probestack";
const TEXT: &[u8] = b".text._RNvCs6aSJSQt6MQz_7___rustc17___rust_probestack";
// Exact pinned Nov 9 native bytes, not an object input or a code generator.
// Text SHA-256 c82ce925bbe1d031c325313f9ca060605420fb5741f1e12c64c037a246e7bffc.
const BODY: &[u8] = b"\x55\x48\x89\xe5\x49\x89\xc3\x49\x81\xfb\x00\x10\x00\x00\x76\x1c\x48\x81\xec\x00\x10\x00\x00\x48\x85\x64\x24\x08\x49\x81\xeb\x00\x10\x00\x00\x49\x81\xfb\x00\x10\x00\x00\x77\xe4\x4c\x29\xdc\x48\x85\x64\x24\x08\x48\x01\xc4\xc9\xc3";
// Single CIE + FDE, including the zero PC-relative relocation field at 0x20.
const FRAME: &[u8] = b"\x14\x00\x00\x00\x00\x00\x00\x00\x01\x7a\x52\x00\x01\x78\x10\x01\x1b\x0c\x07\x08\x90\x01\x00\x00\x1c\x00\x00\x00\x1c\x00\x00\x00\x00\x00\x00\x00\x39\x00\x00\x00\x00\x41\x0e\x10\x86\x02\x43\x0d\x06\x74\x0d\x07\x0e\x08\x00\x00";

pub(crate) fn verify(file: &object::File<'_>, node: Node) -> Result<()> {
    use object::read::elf::{SectionHeader, Sym};
    let object::File::Elf64(raw) = file else { return Err("expected ELF64".into()); };
    let mut names = BTreeSet::new();
    let (mut text, mut frame, mut rela, mut symtab) = (None, None, None, None);
    for sec in raw.sections() {
        let name = sec.name_bytes().map_err(err)?;
        let hdr = sec.elf_section_header();
        let ty = hdr.sh_type(raw.endian());
        let flags = hdr.sh_flags(raw.endian());
        let addr = hdr.sh_addr(raw.endian());
        if addr != 0 || !names.insert(name) {
            return Err(format!("nonzero address or duplicate section: {}", label(name)));
        }
        match name {
            TEXT if ty == elf::SHT_PROGBITS && flags == 6 => {
                if sec.index().0 != node.1 || node.2 != 0 || sec.data().map_err(err)? != BODY {
                    return Err("pinned probestack text bytes or range differ".into());
                }
                text = Some(sec.index());
            }
            b".eh_frame" if matches!(ty, elf::SHT_X86_64_UNWIND | elf::SHT_PROGBITS) && flags == 2 => {
                if sec.data().map_err(err)? != FRAME {
                    return Err("pinned probestack CIE/FDE bytes differ".into());
                }
                frame = Some(sec);
                continue;
            }
            b".rela.eh_frame" if ty == elf::SHT_RELA && flags == u64::from(elf::SHF_INFO_LINK) => {
                if sec.size() != 24 || hdr.sh_entsize(raw.endian()) != 24 {
                    return Err("expected one FDE relocation entry".into());
                }
                rela = Some((hdr.sh_link(raw.endian()), hdr.sh_info(raw.endian())));
            }
            b".symtab" if ty == elf::SHT_SYMTAB && flags == 0 => symtab = Some(sec.index()),
            b".strtab" | b".shstrtab" if ty == elf::SHT_STRTAB && flags == 0 => (),
            b".text" if ty == elf::SHT_PROGBITS && flags == 6 && sec.size() == 0 => (),
            b".data" if ty == elf::SHT_PROGBITS && flags == 3 && sec.size() == 0 => (),
            b".bss" if ty == elf::SHT_NOBITS && flags == 3 && sec.size() == 0 => (),
            b".note.GNU-stack" if ty == elf::SHT_PROGBITS && flags == 0 && sec.size() == 0 => (),
            b".comment" if ty == elf::SHT_PROGBITS && flags == 0x30 && hdr.sh_entsize(raw.endian()) == 1 => (),
            _ => return Err(format!("unexpected pinned probestack member section {}", label(name))),
        }
        if sec.relocations().next().is_some() {
            return Err("only the FDE may have a relocation".into());
        }
    }
    let (text, frame, symtab) = (
        text.ok_or("missing pinned text section")?,
        frame.ok_or("missing pinned frame section")?,
        symtab.ok_or("missing pinned member symtab")?,
    );
    if rela != Some((symtab.0 as u32, frame.index().0 as u32)) {
        return Err("FDE relocation section does not link to the exact frame and symbol table".into());
    }

    let mut fun = None;
    for sym in raw.symbols() {
        let name = sym.name_bytes().map_err(err)?;
        let object::SymbolFlags::Elf { st_info, st_other } = sym.flags() else {
            return Err("non-ELF symbol".into());
        };
        match (st_info >> 4, st_info & 15) {
            (elf::STB_GLOBAL, elf::STT_FUNC)
                if name == SYMBOL && st_other == elf::STV_HIDDEN
                    && sym.section_index() == Some(text)
                    && sym.address() == 0 && sym.size() == BODY.len() as u64 =>
            {
                if fun.replace(sym.index()).is_some() { return Err("duplicate probestack definition".into()); }
            }
            (elf::STB_LOCAL, elf::STT_SECTION)
                if matches!(sym.section_index(), Some(ix) if ix == text || ix == frame.index())
                    && name.is_empty() && st_other == 0 && sym.address() == 0 && sym.size() == 0 => (),
            (elf::STB_LOCAL, elf::STT_FILE)
                if sym.elf_symbol().st_shndx(raw.endian()) == elf::SHN_ABS
                    && st_other == 0 && sym.address() == 0 && sym.size() == 0 => (),
            _ => return Err(format!("unexpected pinned probestack member symbol {}", label(name))),
        }
    }
    let fun = fun.ok_or("missing exact GLOBAL HIDDEN sized probestack definition")?;
    let mut relocs = frame.relocations();
    let (off, r) = relocs.next().ok_or("missing FDE relocation")?;
    if off != 0x20 || relocs.next().is_some() || r.size() != 32 || r.has_implicit_addend()
        || r.addend() != 0 || !matches!(r.flags(), RelocationFlags::Elf { r_type: elf::R_X86_64_PC32 }) {
        return Err("invalid pinned FDE relocation shape".into());
    }
    let proper_target = match r.target() {
        RelocationTarget::Section(ix) => ix == text,
        RelocationTarget::Symbol(ix) if ix == fun => true,
        RelocationTarget::Symbol(ix) => {
            let sym = file.symbol_by_index(ix).map_err(err)?;
            sym.kind() == SymbolKind::Section && sym.section_index() == Some(text)
                && sym.address() == 0
        }
        _ => false,
    };
    if !proper_target { return Err("pinned FDE relocation does not target the exact executable section".into()); }
    Ok(())
}
