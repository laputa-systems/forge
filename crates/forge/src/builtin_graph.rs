//! IR-only audit for the exact freestanding compiler-builtins lane.
//!
//! Overlay proposed helper edges on the IR without changing native code admission.
//! The graph is conservative: ambiguous imports, indirect calls, assembly-only
//! bodies and known implicit runtime edges cannot masquerade as safe calls.
use std::collections::{BTreeMap, BTreeSet};

use crate::{Error, codegen::legalize::func_id_libcall, ir::{
    ArgPurpose, BinaryOp, FuncId, Inst, InstData, Linkage, Module, StackProtector, Type,
}};

type Node = (usize, FuncId);

type Site = (Node, Inst);
type Globals<'a> = BTreeMap<&'a str, Vec<Node>>;

#[derive(Clone, Copy)]
struct Rewrite {
    name: &'static str,
    target: Node,
}

/// Private, borrowed proof for one CGU. The only constructor is the
/// archive-owned audit-and-rewrite transaction below.
pub(crate) struct CguProof<'a> {
    unit: usize,
    rewrites: &'a BTreeMap<Site, Rewrite>,
}

impl CguProof<'_> {
    /// Same-CGU definitions retain their existing FuncId; cross-CGU calls
    /// use the normal import path. Names alone never grant a rewrite.
    pub(crate) fn binding(&self, id: FuncId, inst: Inst, name: &str) -> Result<Option<FuncId>, Error> {
        match self.rewrites.get(&((self.unit, id), inst)) {
            Some(r) if r.name == name => Ok((r.target.0 == self.unit).then_some(r.target.1)),
            _ => Err(Error(format!("unproved freestanding compiler-builtins rewrite to {name}"))),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View { Diagnostic, Prospective, Actual }

#[derive(Default, PartialEq, Eq)]
struct Coverage {
    roots: BTreeSet<Node>,
    complete: BTreeSet<Node>,
    edges: BTreeSet<(Node, Node)>,
}

struct Audit {
    coverage: Coverage,
    rewrites: BTreeMap<Site, Rewrite>,
}

pub(crate) fn audit(modules: &[&Module]) -> Result<(usize, usize), Error> {
    let proof = inspect(modules, View::Diagnostic)?;
    Ok((proof.coverage.roots.len(), proof.coverage.complete.len()))
}

pub(crate) fn prelegalize(mut modules: Vec<Module>) -> Result<(Vec<Module>, (usize, usize)), Error> {
    if modules.is_empty() {
        return Err(Error("cannot audit an empty freestanding compiler-builtins archive".into()));
    }
    for m in &mut modules {
        crate::ir::verify::verify_module(m).map_err(|e| Error(format!("before archive prelegalization: {e}")))?;
        super::soft_float::normalize_half_division(m);
        crate::ir::verify::verify_module(m).map_err(|e| Error(format!("after half-division normalization: {e}")))?;
    }
    // Borrow *all* source CGUs before any rewrite. Clearing these
    // borrows does not expose the proof or a partly legalized archive.
    let refs = modules.iter().collect::<Vec<_>>();
    let before = inspect(&refs, View::Prospective)?;
    drop(refs);
    for (unit, m) in modules.iter_mut().enumerate() {
        super::soft_float::legalize_audited(m, &CguProof { unit, rewrites: &before.rewrites })?;
        crate::ir::verify::verify_module(m).map_err(|e| Error(format!("after archive prelegalization: {e}")))?;
    }

    let refs = modules.iter().collect::<Vec<_>>();
    let after = inspect(&refs, View::Actual)?;
    if before.coverage != after.coverage {
        return Err(Error("archive prelegalization changed helper root or dependency coverage".into()));
    }
    let globals = definitions(&refs);
    for (&(caller, inst), r) in &before.rewrites {
        let m = refs[caller.0];
        let Some(&InstData::Call { callee, .. }) = m.body(caller.1).and_then(|f| f.insts.get(inst.index())) else {
            return Err(Error(format!("proved rewrite to {} did not produce a direct call", r.name)));
        };
        let name = called_symbol(m, callee)?;
        if name != r.name || resolve(&refs, &globals, Some(caller.0), name)? != r.target {
            return Err(Error(format!("proved rewrite to {} changed target", r.name)));
        }
    }
    drop(globals);
    drop(refs);

    // The ordinary guarded pass is the one native compilation would run.
    // Prove a second pass cannot introduce or silently alter canonical IR.
    for m in &mut modules {
        let canonical = |m: &Module| crate::ir::sidecar::encode_wire_module(m)
            .map_err(|e| Error(format!("encode canonical freestanding compiler-builtins IR: {e}")));
        let before = canonical(m)?;
        super::soft_float::legalize(m, true)?;
        if before != canonical(m)? {
            return Err(Error("guarded freestanding compiler-builtins legalization was not idempotent".into()));
        }
    }
    Ok((modules, (after.coverage.roots.len(), after.coverage.complete.len())))
}

fn definitions<'a>(modules: &[&'a Module]) -> Globals<'a> {
    let mut globals = BTreeMap::<&str, Vec<Node>>::new();
    for (unit, m) in modules.iter().enumerate() {
        for (i, d) in m.decls.funcs.iter().enumerate() {
            if d.linkage.is_definition() && d.linkage != Linkage::Local {
                globals.entry(&d.name).or_default().push((unit, FuncId::new(i)));
            }
        }
    }
    globals
}

fn inspect(modules: &[&Module], view: View) -> Result<Audit, Error> {
    let globals = definitions(modules);
    let mut coverage = Coverage::default();
    let mut rewrites = BTreeMap::new();
    for (unit, m) in modules.iter().enumerate() {
        for (id, f) in m.defined_funcs() {
            for (_, i) in f.layout_insts() {
                let inst = *f.inst(i);
                if let Some(name) = super::soft_float::proposed_helper(f, inst) {
                    if view == View::Actual {
                        return Err(Error(format!("{}: prospective {name} remains after archive prelegalization", f.name)));
                    }
                    let target = resolve(modules, &globals, Some(unit), name)?;
                    if view == View::Prospective {
                        let sig = super::soft_float::proposed_helper_signature(f, inst)?;
                        let d = modules[target.0].decls.func(target.1);
                        let actual = super::soft_float::carrier_signature(&d.sig)?;
                        if !d.nounwind || actual != sig {
                            return Err(Error(format!(
                                "{}: incompatible ABI or unwind contract for {name}: \
                                 expected carrier {sig:?}, actual carrier {actual:?}, raw {:?}, nounwind={}",
                                f.name, d.sig, d.nounwind,
                            )));
                        }
                        rewrites.insert(((unit, id), i), Rewrite { name, target });
                    }
                    coverage.roots.insert(target);
                }
                if let InstData::Call { callee, .. } = inst {
                    let name = called_symbol(m, callee)?;
                    if super::soft_float::HELPERS.contains(&name) {
                        let target = resolve(modules, &globals, Some(unit), name)?;
                        if view != View::Diagnostic
                            && let Some(caller) = m.decls.funcs.get(callee.index())
                        {
                            let def = modules[target.0].decls.func(target.1);
                            if super::soft_float::carrier_signature(&caller.sig)?
                                != super::soft_float::carrier_signature(&def.sig)?
                                || (caller.nounwind && !def.nounwind)
                            {
                                return Err(Error(format!("{}: incompatible ABI or unwind contract for {name}", f.name)));
                            }
                        }
                        coverage.roots.insert(target);
                    }
                }
            }
        }
    }
    let mut visiting = Vec::new();
    for node in coverage.roots.clone() {
        walk(modules, &globals, view, node, &mut visiting, &mut coverage.complete, &mut coverage.edges)?;
    }
    Ok(Audit { coverage, rewrites })
}

fn called_symbol(m: &Module, callee: FuncId) -> Result<&str, Error> {
    if let Some(lc) = func_id_libcall(callee) {
        return Ok(lc.symbol_name());
    }
    m.decls.funcs.get(callee.index()).map(|d| d.name.as_str())
        .ok_or_else(|| Error("invalid direct call in freestanding compiler-builtins audit".into()))
}

fn resolve(
    modules: &[&Module],
    globals: &Globals<'_>,
    local: Option<usize>,
    name: &str,
) -> Result<Node, Error> {
    if let Some(unit) = local
        && let Some(id) = modules[unit].decls.func_by_name(name)
        && modules[unit].decls.func(id).linkage == Linkage::Local
    {
        return Ok((unit, id));
    }
    match globals.get(name).map(Vec::as_slice) {
        Some([node]) => Ok(*node),
        Some(_) => Err(Error(format!("ambiguous helper dependency {name} across compiler-builtins CGUs"))),
        None => Err(Error(format!("unresolved helper dependency {name} across compiler-builtins CGUs"))),
    }
}

fn walk(
    modules: &[&Module],
    globals: &Globals<'_>,
    view: View,
    node: Node,
    visiting: &mut Vec<Node>,
    completed: &mut BTreeSet<Node>,
    resolved_edges: &mut BTreeSet<(Node, Node)>,
) -> Result<(), Error> {
    if completed.contains(&node) {
        return Ok(());
    }
    let (unit, id) = node;
    let m = modules[unit];
    let name = &m.decls.func(id).name;
    if let Some(start) = visiting.iter().position(|&n| n == node) {
        let path = visiting[start..].iter().map(|&(u, f)| modules[u].decls.func(f).name.as_str())
            .chain(std::iter::once(name.as_str())).collect::<Vec<_>>().join(" -> ");
        return Err(Error(format!("freestanding compiler-builtins helper cycle: {path}")));
    }
    let f = m.body(id).ok_or_else(|| Error(format!("{name}: helper dependency has no auditable IR body")))?;
    if f.stack_protector != StackProtector::None {
        return Err(Error(format!("{name}: stack protector is unaudited in a helper dependency")));
    }
    if visiting.len() == 1024 {
        return Err(Error(format!("{name}: excessive helper dependency depth")));
    }
    visiting.push(node);
    for (_, i) in f.layout_insts() {
        let mut edges = [None, None];
        let inst = *f.inst(i);
        if view != View::Actual && let Some(name) = super::soft_float::proposed_helper(f, inst) {
            edges[0] = Some(name);
        }
        match inst {
            InstData::CallIndirect { .. } =>
                return Err(Error(format!("{name}: indirect call in a helper dependency"))),
            InstData::Invoke { .. } if view != View::Diagnostic =>
                return Err(Error(format!("{name}: invoke/unwind flow in a helper dependency"))),
            InstData::Call { callee, .. } => {
                edges[0] = Some(called_symbol(m, callee)?);
                // x86 lowers a large by-value argument to a memcpy.
                if let Some(d) = m.decls.funcs.get(callee.index())
                    && d.sig.params.iter().any(|p| matches!(p.purpose, ArgPurpose::ByVal { size, .. } if size > 64))
                {
                    edges[1] = Some("memcpy");
                }
            }
            // Even when subsequently inlined, conservatively count this edge.
            InstData::MemOp { kind, .. } => edges[0] = Some(kind.name()),
            InstData::Binary { op, args } if f.value_type(args[0]) == Type::I128 => {
                edges[0] = match op {
                    BinaryOp::Sdiv => Some("__divti3"),
                    BinaryOp::Udiv => Some("__udivti3"),
                    BinaryOp::Srem => Some("__modti3"),
                    BinaryOp::Urem => Some("__umodti3"),
                    _ => None,
                };
            }
            _ => {}
        }
        for edge in edges.into_iter().flatten() {
            let target = resolve(modules, globals, Some(unit), edge)
                .map_err(|e| Error(format!("{name} -> {edge}: {e}")))?;
            resolved_edges.insert((node, target));
            walk(modules, globals, view, target, visiting, completed, resolved_edges)?;
        }
    }
    visiting.pop();
    completed.insert(node);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::parse::parse_module;

    #[test]
    fn disjoint_cgus_allow_libm_to_leaf_helper_without_native_emission() {
        let libm = parse_module("func @libm(f64, f64) -> f64 export {\nblock0(a: f64, b: f64):\n  r = fmul a, b\n  return r\n}\n").unwrap();
        let leaf = parse_module("func @__muldf3(i64, i64) -> i64 export {\nblock0(a: i64, b: i64):\n  return a\n}\n").unwrap();
        assert_eq!(audit(&[&libm, &leaf]).unwrap(), (1, 1));
    }

    #[test]
    fn disjoint_cgus_cannot_hide_runtime_helper_cycle() {
        let helper = parse_module("decl @worker(f64, f64) -> f64 import\nfunc @__muldf3(f64, f64) -> f64 export {\nblock0(a: f64, b: f64):\n  r = call @worker(a, b)\n  return r\n}\n").unwrap();
        let worker = parse_module("func @worker(f64, f64) -> f64 export {\nblock0(a: f64, b: f64):\n  r = fmul a, b\n  return r\n}\n").unwrap();
        let err = audit(&[&helper, &worker]).unwrap_err().to_string();
        assert!(err.contains("__muldf3 -> worker -> __muldf3"), "{err}");
    }
    #[test]
    fn missing_cross_cgu_helper_never_becomes_a_proof() {
        let libm = parse_module("func @libm(f64, f64) -> f64 export {\nblock0(a: f64, b: f64):\n  r = fmul a, b\n  return r\n}\n").unwrap();
        let err = audit(&[&libm]).unwrap_err().to_string();
        assert!(err.contains("unresolved helper dependency __muldf3"), "{err}");
    }


    fn module(src: &str, nounwind: &[&str]) -> Module {
        let mut m = parse_module(src).unwrap();
        for &name in nounwind {
            let id = m.decls.func_by_name(name).unwrap();
            m.decls.funcs[id.index()].nounwind = true;
        }
        m
    }

    const MULTIPLY: &str = "func @libm(f64, f64) -> f64 export {\nblock0(a: f64, b: f64):\n  r = fmul a, b\n  return r\n}\n";
    const MUL_LEAF: &str = "func @__muldf3(f64, f64) -> f64 export {\nblock0(a: f64, b: f64):\n  return a\n}\n";
    const ADD_LEAF: &str = "func @__adddf3(i64, i64) -> i64 export {\nblock0(a: i64, b: i64):\n  return b\n}\n";

    #[test]
    fn prelegalization_keeps_same_cgu_helper_definition_and_native_guard() {
        for linkage in ["export", "local"] {
            let source = format!("{MULTIPLY}{}", MUL_LEAF.replace("export", linkage));
            let m = module(&source, &["__muldf3"]);
            let libm = m.decls.func_by_name("libm").unwrap();
            let helper = m.decls.func_by_name("__muldf3").unwrap();
            let mut normal = m.clone();
            let err = super::super::soft_float::legalize(&mut normal, false).unwrap_err().to_string();
            assert!(err.contains("recursive"), "{err}");

            let (out, counts) = prelegalize(vec![m]).unwrap();
            assert_eq!(counts, (1, 1));
            let m = &out[0];
            assert_eq!(m.decls.funcs.len(), 2);
            assert!(m.decls.func(helper).linkage.is_definition());
            assert!(m.decls.func(helper).nounwind);
            assert!(m.body(helper).is_some());
            assert!(m.body(libm).unwrap().insts.iter().any(|i| matches!(i,
                InstData::Call { callee, .. } if *callee == helper)));
        }
    }

    #[test]
    fn prelegalization_preserves_archive_order_and_recurses_through_all_proved_roots() {
        let mu = module("decl @worker(f64, f64) -> f64 import\nfunc @__muldf3(f64, f64) -> f64 export {\nblock0(a: f64, b: f64):\n  r = call @worker(a, b)\n  return r\n}\n", &["__muldf3"]);
        let worker = module("func @worker(f64, f64) -> f64 export {\nblock0(a: f64, b: f64):\n  r = fadd a, b\n  return r\n}\n", &[]);
        let mut normal = worker.clone();
        let err = super::super::soft_float::legalize(&mut normal, true).unwrap_err().to_string();
        assert!(err.contains("recursive"), "{err}");

        let (out, counts) = prelegalize(vec![module(MULTIPLY, &[]), mu, worker, module(ADD_LEAF, &["__adddf3"])]).unwrap();
        assert_eq!(counts, (2, 3));
        for (m, first) in out.iter().zip(["libm", "__muldf3", "worker", "__adddf3"]) {
            assert_eq!(m.defined_funcs().next().unwrap().1.name, first);
        }
        for (unit, name) in [(0, "__muldf3"), (2, "__adddf3")] {
            let d = out[unit].decls.func(out[unit].decls.func_by_name(name).unwrap());
            assert_eq!(d.linkage, Linkage::Import);
            assert!(d.nounwind);
        }
    }

    #[test]
    fn exact_carrier_abi_and_nounwind_are_independent_requirements() {
        use crate::ir::{ArgExt, CallConv};

        let caller = || module(&MULTIPLY.replace("f64", "f32").replace("fmul", "fadd"), &[]);
        let leaf = || module(&MUL_LEAF.replace("f64", "f32").replace("__muldf3", "__addsf3"), &["__addsf3"]);
        let err = |helper| prelegalize(vec![caller(), helper]).unwrap_err().to_string();

        // Same FnAbi shape as the pinned extern C __addsf3.
        let (out, counts) = prelegalize(vec![caller(), leaf()]).unwrap();
        assert_eq!(counts, (1, 1));
        let callee = out[1].decls.func_by_name("__addsf3").unwrap();
        let expected = crate::ir::Signature::new(&[Type::I32, Type::I32], &[Type::I32]);
        assert_eq!(out[1].decls.func(callee).sig, expected);

        let mut no_fact = leaf();
        no_fact.decls.funcs[callee.index()].nounwind = false;
        let diagnostic = err(no_fact);
        assert!(diagnostic.contains("nounwind=false"), "{diagnostic}");
        assert!(diagnostic.contains(&format!("actual carrier {expected:?}")), "{diagnostic}");

        for alter in [
            |sig: &mut crate::ir::Signature| sig.call_conv = CallConv::Win64,
            |sig: &mut crate::ir::Signature| sig.params[0].ext = ArgExt::Zext,
        ] {
            let mut wrong = leaf();
            alter(&mut wrong.decls.funcs[callee.index()].sig);
            alter(&mut wrong.bodies[callee.index()].as_mut().unwrap().sig);
            let diagnostic = err(wrong);
            assert!(diagnostic.contains("incompatible ABI or unwind") && diagnostic.contains("nounwind=true"),
                    "{diagnostic}");
        }
    }

    #[test]
    fn prelegalization_rejects_signature_unwind_ambiguity_cycles_and_unsupported_ops() {
        let fresh = || module(MULTIPLY, &[]);
        let reject = |modules| prelegalize(modules).unwrap_err().to_string();
        let mismatch = module(&MUL_LEAF.replace("f64", "i32"), &["__muldf3"]);
        assert!(reject(vec![fresh(), mismatch]).contains("incompatible ABI or unwind"));
        assert!(reject(vec![fresh(), module(MUL_LEAF, &[])]).contains("incompatible ABI or unwind"));
        let helper = || module(MUL_LEAF, &["__muldf3"]);
        assert!(reject(vec![fresh(), helper(), helper()]).contains("ambiguous"));
        assert!(reject(vec![fresh()]).contains("unresolved"));
        let cyc = module(&MULTIPLY.replace("@libm", "@__muldf3"), &["__muldf3"]);
        assert!(reject(vec![cyc]).contains("__muldf3 -> __muldf3"));
        let sqrt = module("func @f(f64) -> f64 export {\nblock0(a: f64):\n  r = sqrt.f64 a\n  return r\n}\n", &[]);
        assert!(reject(vec![fresh(), helper(), sqrt]).contains("unsupported freestanding soft-float operation sqrt"));
    }

    #[test]
    fn half_division_proves_each_normalized_call_and_refuses_missing_or_cyclic_providers() {
        const CALLER: &str = "func @half_div(f16, f16) -> f16 export {\nblock0(a: f16, b: f16):\n  r = fdiv a, b\n  return r\n}\n";
        const EXTEND: &str = "func @__extendhfsf2(f16) -> f32 export {\nblock0(a: f16):\n  z = fconst.f32 0\n  return z\n}\n";
        const DIVIDE: &str = "func @__divsf3(f32, f32) -> f32 export {\nblock0(a: f32, b: f32):\n  return a\n}\n";
        const TRUNCATE: &str = "func @__truncsfhf2(f32) -> f16 export {\nblock0(a: f32):\n  z = fconst.f16 0\n  return z\n}\n";
        let providers = [
            ("__extendhfsf2", EXTEND), ("__divsf3", DIVIDE), ("__truncsfhf2", TRUNCATE),
        ];
        let make = || std::iter::once(module(CALLER, &[]))
            .chain(providers.iter().map(|&(name, text)| module(text, &[name])))
            .collect::<Vec<_>>();
        let (out, counts) = prelegalize(make()).unwrap();
        assert_eq!(counts, (3, 3));
        let f = out[0].defined_funcs().next().unwrap().1;
        let calls: Vec<_> = f.layout_insts().filter_map(|(_, i)| match *f.inst(i) {
            InstData::Call { callee, .. } => Some(called_symbol(&out[0], callee).unwrap()),
            _ => None,
        }).collect();
        assert_eq!(calls, ["__extendhfsf2", "__extendhfsf2", "__divsf3", "__truncsfhf2"]);
        for (i, (name, _)) in providers.iter().enumerate() {
            let mut input = make();
            input.remove(i + 1);
            let err = prelegalize(input).unwrap_err().to_string();
            assert!(err.contains("unresolved") && err.contains(name), "{err}");
        }

        let mut input = make();
        input[2] = module("decl @half_div(f16, f16) -> f16 import\nfunc @__divsf3(f32, f32) -> f32 export {\nblock0(a: f32, b: f32):\n  h = fconst.f16 0x3c00\n  r = call @half_div(h, h)\n  return a\n}\n", &["__divsf3"]);
        let err = prelegalize(input).unwrap_err().to_string();
        assert!(err.contains("__divsf3 -> half_div -> __divsf3"), "{err}");
    }
}
