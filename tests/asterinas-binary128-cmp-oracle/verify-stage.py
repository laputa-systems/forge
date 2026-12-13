"""Validate exact Nov 9 comparison inventory independently of the probe."""
import argparse
import hashlib
import json
import re
from pathlib import Path

GRAPH = "8afcd2e625c6a25931fe600a5cd9777866b8e1db7f7c58f98d21ec6029ea13ee"
PREFIX = "1822944698280730987:"
WORKER = PREFIX + "2579177281031528484:Discriminant(0):[f128]"
UNORD = PREFIX + "6742840487164504394:Discriminant(0):[f128]"
WEAK = dict(zip(("eq", "ge", "gt", "le", "lt", "ne", "unord"), (4, 8, 12, 7, 12, 15, 4)))
OWNER = "compiler_builtins.194c668b7234616b-cgu."
SOURCE = "float::cmp::"


def require(test, reason):
    if not test:
        raise ValueError(reason)


def verify(mono, trace):
    rows = [line.removeprefix("QAC_ROW\t") for line in trace.splitlines() if line.startswith("QAC_ROW\t")]
    nodes = {parts[1]: parts[2:] for row in rows if (parts := row.split("\t"))[0] == "N"}
    args = re.compile(r"f128/Direct\([^;]*\)/16/16;f128/Direct\([^;]*\)/16/16")
    worker = nodes.get(WORKER, [])
    require(len(worker) == 3 and worker[0] == "Rust/false/false" and args.fullmatch(worker[1])
            and re.fullmatch(r"float::cmp::Result/Direct\(.*\)/1/1", worker[2]), "wrong cmp worker ABI")
    unord = nodes.get(UNORD, [])
    require(len(unord) == 3 and unord[0] == "Rust/false/false" and args.fullmatch(unord[1])
            and re.fullmatch(r"bool/Direct\(.*arg_ext: Zext.*\)/1/1", unord[2]), "wrong unord worker ABI")
    require(hashlib.sha256("".join(row + "\n" for row in rows).encode()).hexdigest() == GRAPH,
            "wrong or incomplete typed comparator graph")
    items = {}
    for line in trace.splitlines():
        if line.startswith("QAC_ITEM\t"):
            _, key, path, link = line.split("\t")
            require(key not in items, "duplicate typed item")
            items[key] = (path, link)
    require(items.get(WORKER, (None,))[0] == SOURCE + "cmp"
            and items.get(UNORD, (None, None)) == ("unord", "_RINvNtNtCs2aF6zGDbjex_17compiler_builtins5float3cmp5unordC4f128EB6_"), "wrong typed worker identity")

    expected = {SOURCE + key + "::<f128>": (13, "Internal") for key in ("cmp", "unord")}
    for suffix, unit in WEAK.items():
        name = "__" + suffix + "tf2"
        expected[SOURCE + name] = (13, "External")
        expected[SOURCE + name + "::" + name] = (unit, "WeakAny")
    observed = {}
    for line in mono.splitlines():
        match = re.fullmatch(r"MONO_ITEM fn (.+) @@ (.+)", line)
        if not match or match[1] not in expected:
            continue
        require(match[1] not in observed, "duplicate CGU owner record")
        observed[match[1]] = match[2]
    require(observed == {n: f"{OWNER}{unit:02}[{linkage}]" for n, (unit, linkage) in expected.items()},
            "wrong, ambiguous or incomplete CGU ownership")

    for worker_id, suffixes in [(WORKER, set(WEAK) - {"unord"}), (UNORD, {"unord"})]:
        callers = [
            items[key][0] for row in rows if (r := row.split("\t"))[0] == "E"
            and r[3] == worker_id and (key := r[1]) in items
        ]
        require(sorted(callers) == sorted(SOURCE + "__" + x + "tf2" for x in suffixes),
                "wrong worker caller edges")
    require('quad cmp closure inventory only; no artifact emitted' in trace, "missing terminal no-output diagnostic")
    return {"schema": 1, "mode": "diagnostic-only", "typed_graph_sha256": GRAPH,
            "typed_nodes": len(nodes), "typed_edges": len(rows) - len(nodes),
            "owners": observed}


def negatives(mono, trace):
    row = next(line for line in trace.splitlines() if line.startswith("QAC_ROW\tN\t" + WORKER + "\t"))
    for label, changed in [
        ("same-size integer input", row.replace("f128/Direct", "u128/Direct", 1)),
        ("same-size vector input", row.replace("f128/Direct", "v128/Direct", 1)),
        ("wrong enum result", row.replace("float::cmp::Result", "isize").removesuffix("/1/1") + "/8/8"),
    ]:
        try:
            verify(mono, trace.replace(row, changed, 1))
        except ValueError as e:
            require(str(e) == "wrong cmp worker ABI", f"{label}: wrong refusal")
        else:
            raise ValueError(f"{label}: counterfeit proof accepted")
    owner = next(line for line in mono.splitlines() if line.startswith("MONO_ITEM fn float::cmp::cmp::<f128> @@ "))
    for changed in ("", owner + "\n" + owner, owner.replace("cgu.13", "cgu.05")):
        try:
            verify(mono.replace(owner, changed, 1), trace)
        except ValueError as e:
            require("CGU owner" in str(e), "wrong owner refusal")
        else:
            raise ValueError("counterfeit owner proof accepted")


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("directory", type=Path)
    ap.add_argument("--test-negatives", action="store_true")
    a = ap.parse_args()
    require({p.name for p in a.directory.iterdir()} == {"stdout", "stderr"}, "inventory contains another artifact")
    mono, trace = ((a.directory / f).read_text() for f in ("stdout", "stderr"))
    out = verify(mono, trace)
    if a.test_negatives:
        negatives(mono, trace)
        out["negative_controls"] = 6
    print(json.dumps(out, indent=2, sort_keys=True))
