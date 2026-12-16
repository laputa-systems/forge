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
enum View { Prospective, Actual }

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

/// Audit the complete freestanding compiler-builtins helper graph before and
/// after soft-float lowering. Returns modules in input order and counts of
/// helper roots and reachable functions. An error discards the entire set.
pub fn prelegalize(mut modules: Vec<Module>) -> Result<(Vec<Module>, (usize, usize)), Error> {
    if modules.is_empty() {
        return Err(Error("cannot audit an empty freestanding compiler-builtins archive".into()));
    }
    let mut providers = BTreeSet::new();
    for m in &modules {
        crate::ir::verify::verify_module(m).map_err(|e| Error(format!("before archive prelegalization: {e}")))?;
        for d in &m.decls.funcs {
            if d.linkage.is_definition()
                && super::soft_float::HELPERS.contains(&d.name.as_str())
                && !providers.insert(&d.name)
            {
                return Err(Error(format!("ambiguous helper dependency {} across compiler-builtins CGUs", d.name)));
            }
        }
    }
    drop(providers);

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
                        if let Some(caller) = m.decls.funcs.get(callee.index())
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
        if globals.contains_key(name) {
            return Err(Error(format!("ambiguous helper dependency {name} across compiler-builtins CGUs")));
        }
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
            InstData::Invoke { .. } =>
                return Err(Error(format!("{name}: invoke/unwind flow in a helper dependency"))),
            InstData::Call { callee, .. } => {
                edges[0] = Some(called_symbol(m, callee)?);

                if let Some(d) = m.decls.funcs.get(callee.index())
                    && d.sig.params.iter().any(|p| matches!(p.purpose, ArgPurpose::ByVal { size, .. } if size > 64))
                {
                    edges[1] = Some("memcpy");
                }
            }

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
    fn reject_conflicting_helper_definitions_even_without_a_rewrite() {
        for linkage in ["local", "export"] {
            let other = MUL_LEAF.replace("export", linkage).replace("return a", "return b");
            for caller in [MULTIPLY, ""] {
                let err = prelegalize(vec![
                    module(&format!("{caller}{other}"), &["__muldf3"]),
                    module(MUL_LEAF, &["__muldf3"]),
                ]).unwrap_err();
                assert!(err.to_string().contains("ambiguous helper dependency __muldf3"), "{err}");
            }
        }
    }

    #[test]
    fn nounwind_import_cannot_supply_a_missing_provider_fact() {
        let caller = || module(
            "decl @__muldf3(f64, f64) -> f64 import\nfunc @acos(f64, f64) -> f64 export {\nblock0(a: f64, b: f64):\n  r = call @__muldf3(a, b)\n  return r\n}\n",
            &["__muldf3"],
        );
        let err = prelegalize(vec![caller(), module(MUL_LEAF, &[])]).unwrap_err();
        assert!(err.to_string().contains("incompatible ABI or unwind contract for __muldf3"));
        let (out, _) = prelegalize(vec![caller(), module(MUL_LEAF, &["__muldf3"])]).unwrap();
        let helper = out[1].decls.func_by_name("__muldf3").unwrap();
        assert!(out[1].decls.func(helper).nounwind);
    }

    #[test]
    fn exact_carrier_abi_and_nounwind_are_independent_requirements() {
        use crate::ir::{ArgExt, CallConv};

        let caller = || module(&MULTIPLY.replace("f64", "f32").replace("fmul", "fadd"), &[]);
        let leaf = || module(&MUL_LEAF.replace("f64", "f32").replace("__muldf3", "__addsf3"), &["__addsf3"]);
        let err = |helper| prelegalize(vec![caller(), helper]).unwrap_err().to_string();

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
            |sig: &mut crate::ir::Signature| sig.call_conv = CallConv::Cold,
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
    fn binary128_calls_require_an_acyclic_provider() {
        let caller = || module(
            "decl @__multf3(i128, i128) -> i128 import\nfunc @product(i128, i128) -> i128 export {\nblock0(a: i128, b: i128):\n  r = call @__multf3(a, b)\n  return r\n}\n",
            &["__multf3"],
        );
        let missing = prelegalize(vec![caller()]).unwrap_err().to_string();
        assert!(missing.contains("unresolved") && missing.contains("__multf3"), "{missing}");
        let recursive = module(
            "func @__multf3(i128, i128) -> i128 export {\nblock0(a: i128, b: i128):\n  r = call @__multf3(a, b)\n  return r\n}\n",
            &["__multf3"],
        );
        let cycle = prelegalize(vec![caller(), recursive]).unwrap_err().to_string();
        assert!(cycle.contains("__multf3 -> __multf3"), "{cycle}");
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
}
