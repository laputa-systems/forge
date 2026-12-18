##! Preview Cargo's resolved unit shapes using the real Buildlib graph kernel.
use check_graph

type CargoEdge = {index: Int}
type CargoUnit = {dependencies: List[CargoEdge], mode: Str, platform: Str?, features: List[Str]}
type CargoPlan = {version: Int, units: List[CargoUnit], roots: List[Int]}
error PlanError = Bad(message: Str)

pure label(index: Int) -> Str { f"u{index}" }

proc unit_id(index: Int, length: Int) -> Result[Str, Error] {
  if index < 0 or index >= length {
    return Err(PlanError.Bad(message: "unit edge outside declared graph"))
  }
  Ok(label(index))
}

proc preview(plan: CargoPlan) -> Result[List[List[Str]], Error] {
  guard plan.version == 1 and plan.units.len() > 0 else {
    return Err(PlanError.Bad(message: "unsupported Cargo graph schema"))
  }
  let length = plan.units.len()
  var declarations: List[Str] = []
  var needs: Map[List[Str]] = {}
  var idx = 0
  for unit in plan.units {
    let name = label(idx)
    declarations += [name]
    var parents: List[Str] = []
    for parent in unit.dependencies {
      parents += [unit_id(parent.index, length)?]
    }
    needs = needs.set(name, parents)
    idx += 1
  }
  var roots: List[Str] = []
  for root in plan.roots {
    roots += [unit_id(root, length)?]
  }
  let prepared = check_graph.prepare(declarations, needs, roots)?
  var pending = prepared.order.to_set()
  var done: Set[Str] = set.empty()
  var waves: List[List[Str]] = []
  while pending.len() > 0 {
    let eligible = check_graph.ready(prepared, pending, done)?
    if eligible.len() == 0 {
      return Err(PlanError.Bad(message: "no ready Cargo unit after validation"))
    }
    waves += [eligible]
    for name in eligible {
      pending = pending.remove(name)
      done = done.add(name)
    }
  }
  if done.len() != length {
    return Err(PlanError.Bad(message: "declared Cargo units outside root closure"))
  }
  Ok(waves)
}

proc main(...args: List[Str]) -> Result[Int, Error] {
  guard args.len() == 1 else {
    return Err(PlanError.Bad(message: "usage: preview-buildlib-graph.xsh GRAPH.json"))
  }
  let raw = Path(args[0]).read_text()?
  let decoded = json.decode(raw)?.require(CargoPlan)?
  let waves = preview(decoded)?
  let widths = [wave.len() for wave in waves]
  print ${json.encode({units: decoded.units.len(), widths: widths, waves: waves})?}
  Ok(0)
}
