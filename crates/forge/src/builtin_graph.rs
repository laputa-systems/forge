//! Diagnostic-only audit for the exact freestanding compiler-builtins lane.
//!
//! Overlay proposed helper edges on the IR without changing native code admission.
//! The graph is conservative: ambiguous imports, indirect calls, assembly-only
//! bodies and known implicit runtime edges cannot masquerade as safe calls.
use std::collections::{BTreeMap, BTreeSet};

use crate::{Error, codegen::legalize::func_id_libcall, ir::{
    ArgPurpose, BinaryOp, FuncId, InstData, Linkage, Module, StackProtector, Type,
}};

type Node = (usize, FuncId);

pub(crate) fn audit(modules: Vec<Module>) -> Result<(usize, usize), Error> {
    let mut globals = BTreeMap::<&str, Vec<Node>>::new();
    let mut roots = BTreeSet::new();
    for (unit, m) in modules.iter().enumerate() {
        for (i, d) in m.decls.funcs.iter().enumerate() {
            if d.linkage.is_definition() && d.linkage != Linkage::Local {
                globals.entry(&d.name).or_default().push((unit, FuncId::new(i)));
            }
        }
        for f in m.bodies.iter().flatten() {
            for (_, i) in f.layout_insts() {
                if let Some(name) = super::soft_float::proposed_helper(f, *f.inst(i)) {
                    roots.insert(name);
                }
                if let InstData::Call { callee, .. } = *f.inst(i) {
                    let name = called_symbol(m, callee)?;
                    if super::soft_float::HELPERS.contains(&name) {
                        roots.insert(name);
                    }
                }
            }
        }
    }
    let mut completed = BTreeSet::new();
    let mut visiting = Vec::new();
    for name in &roots {
        let node = resolve(&modules, &globals, None, name)?;
        walk(&modules, &globals, node, &mut visiting, &mut completed)?;
    }
    Ok((roots.len(), completed.len()))
}

fn called_symbol(m: &Module, callee: FuncId) -> Result<&str, Error> {
    if let Some(lc) = func_id_libcall(callee) {
        return Ok(lc.symbol_name());
    }
    m.decls.funcs.get(callee.index()).map(|d| d.name.as_str())
        .ok_or_else(|| Error("invalid direct call in freestanding compiler-builtins audit".into()))
}

fn resolve(
    modules: &[Module],
    globals: &BTreeMap<&str, Vec<Node>>,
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
    modules: &[Module],
    globals: &BTreeMap<&str, Vec<Node>>,
    node: Node,
    visiting: &mut Vec<Node>,
    completed: &mut BTreeSet<Node>,
) -> Result<(), Error> {
    if completed.contains(&node) {
        return Ok(());
    }
    let (unit, id) = node;
    let m = &modules[unit];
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
        if let Some(name) = super::soft_float::proposed_helper(f, inst) {
            edges[0] = Some(name);
        }
        match inst {
            InstData::CallIndirect { .. } =>
                return Err(Error(format!("{name}: indirect call in a helper dependency"))),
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
            walk(modules, globals, target, visiting, completed)?;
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
        assert_eq!(audit(vec![libm, leaf]).unwrap(), (1, 1));
    }

    #[test]
    fn disjoint_cgus_cannot_hide_runtime_helper_cycle() {
        let helper = parse_module("decl @worker(f64, f64) -> f64 import\nfunc @__muldf3(f64, f64) -> f64 export {\nblock0(a: f64, b: f64):\n  r = call @worker(a, b)\n  return r\n}\n").unwrap();
        let worker = parse_module("func @worker(f64, f64) -> f64 export {\nblock0(a: f64, b: f64):\n  r = fmul a, b\n  return r\n}\n").unwrap();
        let err = audit(vec![helper, worker]).unwrap_err().to_string();
        assert!(err.contains("__muldf3 -> worker -> __muldf3"), "{err}");
    }
    #[test]
    fn missing_cross_cgu_helper_never_becomes_a_proof() {
        let libm = parse_module("func @libm(f64, f64) -> f64 export {\nblock0(a: f64, b: f64):\n  r = fmul a, b\n  return r\n}\n").unwrap();
        let err = audit(vec![libm]).unwrap_err().to_string();
        assert!(err.contains("unresolved helper dependency __muldf3"), "{err}");
    }

}
