//! The constants that the code of a module reads
//! ([`CompiledFunction::constants`]), for the x86-64 ELF writer.
//! They go to read-only data, as with LLVM: a function's
//! symbol, unwind range and section hold instructions only, which is what
//! disassemblers and post-link optimizers (BOLT) expect.

use forge_codegen::CompiledFunction;
use forge_ir::FuncId;
use rustc_hash::FxHashMap;

/// One distinct constant of the module.
pub(crate) struct Entry<'a> {
    pub(crate) bytes: &'a [u8],
    /// The strictest alignment any of its readers needs.
    pub(crate) align: u32,
    /// Index of the first function that reads it.
    pub(crate) owner: usize,
}

impl Entry<'_> {
    /// The size of a constant that a linker can merge by content: a power of
    /// two from 4 to 64 bytes. Such a constant is aligned to its size.
    pub(crate) fn literal_size(&self) -> Option<u64> {
        let size = self.bytes.len() as u64;
        (matches!(size, 4 | 8 | 16 | 32 | 64) && u64::from(self.align) <= size).then_some(size)
    }
}

/// The constants of the functions an object contains.
pub(crate) struct Constants<'a> {
    /// In the order of first use.
    pub(crate) entries: Vec<Entry<'a>>,
    /// `(function index, offset of the rel32 in its code, entry index)`.
    pub(crate) refs: Vec<(usize, u32, usize)>,
}

/// Collects the constants of the functions of `funcs` that are emitted, not
/// folded into another (`fcanon`), and shares equal ones.
pub(crate) fn collect<'a>(funcs: &'a [(FuncId, CompiledFunction)], fcanon: &[u32]) -> Constants<'a> {
    let mut entries: Vec<Entry<'a>> = Vec::new();
    let mut refs = Vec::new();
    let mut seen: FxHashMap<&[u8], usize> = FxHashMap::default();
    for (k, (_, cf)) in funcs.iter().enumerate() {
        if fcanon[k] != k as u32 {
            continue;
        }
        for c in &cf.constants {
            let e = *seen.entry(&c.bytes).or_insert_with(|| {
                entries.push(Entry { bytes: &c.bytes, align: c.align, owner: k });
                entries.len() - 1
            });
            entries[e].align = entries[e].align.max(c.align);
            refs.extend(c.refs.iter().map(|&at| (k, at, e)));
        }
    }
    Constants { entries, refs }
}

#[cfg(test)]
mod tests {
    use crate::{ObjectOptions, write_object, write_object_to};
    use forge_codegen::{CompiledFunction, Constant, Triple};
    use forge_ir::{FuncId, ModuleDecls};
    use object::read::elf::{ElfFile64, SectionHeader as _};
    use object::{Endianness, Object, ObjectSection, ObjectSymbol, RelocationFlags, RelocationTarget, elf};

    const F64: [u8; 8] = 0.4f64.to_le_bytes();
    const F32: [u8; 4] = 1.5f32.to_le_bytes();

    /// `n` bytes that are in no other constant, and not in `CODE`.
    fn pattern(n: usize) -> Vec<u8> {
        (0..n).map(|i| (n + i) as u8 | 0x80).collect()
    }

    /// Four 4-byte displacements and a `ret`.
    const CODE: [u8; 17] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xC3];

    fn constant(bytes: &[u8], align: u32, refs: &[u32]) -> Constant {
        Constant { bytes: bytes.to_vec(), align, refs: refs.to_vec() }
    }

    fn func(constants: Vec<Constant>) -> CompiledFunction {
        CompiledFunction { code: CODE.to_vec(), align: 16, constants, ..Default::default() }
    }

    fn module(funcs: &[(&str, CompiledFunction)]) -> (ModuleDecls, Vec<(FuncId, CompiledFunction)>) {
        let mut decls = ModuleDecls::default();
        let funcs = funcs
            .iter()
            .map(|(name, cf)| (decls.declare_func(name, Default::default(), forge_ir::Linkage::Export), cf.clone()))
            .collect();
        (decls, funcs)
    }

    /// Every size of literal, a constant that two functions read, and two
    /// tables that are no literal.
    fn sample() -> (ModuleDecls, Vec<(FuncId, CompiledFunction)>) {
        let cold = CompiledFunction { cold: true, ..func(vec![constant(&pattern(32), 32, &[0]), constant(&pattern(64), 64, &[4])]) };
        module(&[
            ("f", func(vec![constant(&F64, 8, &[0, 8]), constant(&pattern(16), 16, &[4])])),
            ("g", func(vec![constant(&F32, 4, &[0]), constant(&F64, 8, &[4])])),
            ("cold", cold),
            ("t", func(vec![constant(&pattern(12), 2, &[0]), constant(&pattern(40), 8, &[4])])),
        ])
    }

    fn options() -> ObjectOptions {
        ObjectOptions { unwind_info: false, fold_identical: true, ..Default::default() }
    }

    /// The object, the same whether it is streamed or not.
    fn write(triple: &str, (decls, funcs): &(ModuleDecls, Vec<(FuncId, CompiledFunction)>), opts: &ObjectOptions) -> Vec<u8> {
        let triple = Triple::parse(triple).unwrap();
        let bytes = write_object(&triple, decls, funcs, opts).unwrap();
        let mut streamed = Vec::new();
        write_object_to(&triple, decls, funcs, opts, &mut streamed).unwrap();
        assert!(bytes == streamed, "{triple}: streamed object differs");
        bytes
    }

    /// For every function of the sample: its symbol covers `CODE` and
    /// nothing else, and each of its references (a symbol and the offset of
    /// the constant from it) reaches the constant's bytes, aligned, in a
    /// section without instructions.
    fn check<'a>(obj: &impl Object<'a>, prefix: &str, funcs: &[(FuncId, CompiledFunction)], decls: &ModuleDecls, addend: impl Fn(&object::Relocation, &[u8]) -> i64) {
        for (id, cf) in funcs {
            let sym = obj.symbol_by_name(&format!("{prefix}{}", decls.func(*id).name)).unwrap();
            let text = obj.section_by_index(sym.section_index().unwrap()).unwrap();
            let at = sym.address() - text.address();
            let code = &text.data().unwrap()[at as usize..];
            let next = obj.symbols().filter(|s| s.section_index() == sym.section_index() && s.address() > sym.address()).map(|s| s.address() - sym.address()).min();
            let len = next.unwrap_or(code.len() as u64);
            let code = &code[..len as usize];
            assert_eq!(code[16], 0xC3, "{code:02x?}");
            assert!(code[17..].iter().all(|&b| b == 0xCC), "only padding follows the code: {code:02x?}");
            let mut left: Vec<(u64, &Constant)> = cf.constants.iter().flat_map(|c| c.refs.iter().map(move |&r| (at + u64::from(r), c))).collect();
            for (off, r) in text.relocations() {
                let Some(i) = left.iter().position(|l| l.0 == off) else { continue };
                let (_, c) = left.swap_remove(i);
                let RelocationTarget::Symbol(target) = r.target() else { panic!("{r:?}") };
                let target = obj.symbol_by_index(target).unwrap();
                let sec = obj.section_by_index(target.section_index().unwrap()).unwrap();
                assert_eq!(sec.kind(), object::SectionKind::ReadOnlyData, "{:?}", sec.name());
                let from = (target.address() - sec.address()) as i64 + addend(&r, &text.data().unwrap()[off as usize..]);
                assert!(sec.align() >= u64::from(c.align) && (from as u64).is_multiple_of(u64::from(c.align)));
                assert_eq!(&sec.data().unwrap()[from as usize..][..c.bytes.len()], c.bytes);
            }
            assert!(left.is_empty(), "references without a relocation: {left:?}");
        }
        for sec in obj.sections().filter(|s| s.kind() == object::SectionKind::Text) {
            let data = sec.data().unwrap();
            for c in funcs.iter().flat_map(|f| &f.1.constants) {
                assert!(!data.windows(c.bytes.len()).any(|w| w == c.bytes), "constant in {:?}", sec.name());
            }
        }
    }

    /// The addend past the -4 that makes the value relative to the end of
    /// the displacement, in an ELF relocation.
    fn elf_addend(r: &object::Relocation, _: &[u8]) -> i64 {
        assert_eq!(r.flags(), RelocationFlags::Elf { r_type: elf::R_X86_64_PC32 });
        r.addend() + 4
    }

    #[test]
    fn elf_constants_are_mergeable_and_outside_the_functions() {
        let m = sample();
        for (function_sections, no_unique_section_names) in [(true, false), (true, true), (false, false)] {
            let bytes = write("x86_64-unknown-linux-gnu", &m, &ObjectOptions { function_sections, no_unique_section_names, ..options() });
            let obj = ElfFile64::<Endianness>::parse(&*bytes).unwrap();
            check(&obj, "", &m.1, &m.0, elf_addend);
            let e = Endianness::Little;
            for size in [4u64, 8, 16, 32, 64] {
                let sec = obj.section_by_name(&format!(".rodata.cst{size}")).unwrap();
                let hdr = sec.elf_section_header();
                assert_eq!(hdr.sh_flags(e), u64::from(elf::SHF_ALLOC | elf::SHF_MERGE));
                // The f64 of `f` and `g` is one entry.
                assert_eq!((hdr.sh_entsize(e), hdr.sh_addralign(e), hdr.sh_size(e)), (size, size, size));
                // Linkers need a symbol in the section, not its section symbol.
                let sym = obj.symbols().find(|s| s.section_index() == Some(sec.index()) && s.kind() != object::SymbolKind::Section).unwrap();
                assert!(sym.name().unwrap().starts_with(".LCPI") && sym.is_local() && sym.address() == 0);
            }
            assert_eq!(obj.sections().filter(|s| s.name().is_ok_and(|n| n.starts_with(".rodata.cst"))).count(), 5);
            let tables = obj.section_by_name(if function_sections && !no_unique_section_names { ".rodata.t" } else { ".rodata" }).unwrap();
            assert_eq!(tables.elf_section_header().sh_flags(e), u64::from(elf::SHF_ALLOC));
            assert_eq!(tables.size(), if function_sections { 12 } else { 16 + 40 });
        }
    }

    /// Functions whose code differs only by a constant have the same bytes:
    /// the constant keeps them apart. Those that read equal ones fold.
    #[test]
    fn identical_code_folds_only_with_equal_constants() {
        let reads = |v: f64, at| func(vec![constant(&v.to_le_bytes(), 8, &[at])]);
        let m = module(&[("a", reads(1.0, 0)), ("b", reads(2.0, 0)), ("same", reads(1.0, 0)), ("moved", reads(1.0, 4)), ("none", func(Vec::new()))]);
        let (canon, _) = crate::fold::fold_identical(&m.0, &m.1, true);
        assert_eq!(canon, [0, 1, 0, 3, 4]);
        let bytes = write("x86_64-unknown-linux-gnu", &m, &options());
        let obj = object::File::parse(&*bytes).unwrap();
        let refs: usize = obj.sections().filter(|s| s.kind() == object::SectionKind::Text).map(|s| s.relocations().count()).sum();
        assert_eq!(refs, 3, "one reference per body");
    }

    #[test]
    fn malformed_constants_are_refused() {
        let write = |triple: &str, c: Constant| {
            let (decls, funcs) = module(&[("f", func(vec![c]))]);
            write_object(&Triple::parse(triple).unwrap(), &decls, &funcs, &options()).map(|_| ()).map_err(|e| e.0)
        };
        let linux = "x86_64-unknown-linux-gnu";
        assert_eq!(write(linux, constant(&F64, 8, &[13])), Ok(()));
        assert!(write(linux, constant(&F64, 8, &[14])).unwrap_err().contains("outside the function"));
        assert!(write(linux, constant(&F64, 3, &[0])).unwrap_err().contains("aligned to 3"));
        assert!(write(linux, constant(&[], 1, &[0])).unwrap_err().contains("constant of 0 bytes"));
        assert!(write("aarch64-unknown-linux-gnu", constant(&F64, 8, &[0])).unwrap_err().contains("require x86-64"));
    }
}
