#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Independent native relocation walk for this pinned narrowing fixture."""
from collections import Counter, defaultdict
import hashlib
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "asterinas-binary128-add-oracle"))
from audit import ELF, records, require  # noqa: E402

ROOT = "__trunctfdf2"
ARCHIVE_SHA = "dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a"
LITERAL = (
    b"unsafe precondition(s) violated: u128::unchecked_shr cannot overflow\n\n"
    b"This indicates a bug in the program. This Undefined Behavior check is optional, "
    b"and cannot be relied on for safety."
)
TRUNC = b"/work/tc09/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins/src/float/trunc.rs"
CORE = b"/work/tc09/lib/rustlib/src/rust/library/core/src/num/mod.rs"


def walk(members, *, root=None, paths=None, literal_required=True):
    exported = defaultdict(list)
    rels = {}
    for key, elf in members.items():
        for name, binding, _, _, sec, off, _ in elf.sym:
            if name and sec and binding and sec < len(elf.sh):
                exported[name].append((binding, key, sec, off))
        for idx, sec in enumerate(elf.sh):
            if sec[1] == 4 and elf.sh[sec[7]][2] & 2:
                require(sec[6] == elf.symtab and sec[9] == 24, "bad RELA")
                rels[key, sec[7]] = records(elf.contents(idx), "<QQq")

    def resolve(symbol):
        candidates = sorted(exported[symbol])
        require(bool(candidates), f"missing symbol {symbol}")
        require(len(candidates) == 1 or candidates[0][0] != candidates[1][0],
                f"ambiguous binding for {symbol}")
        return candidates[0][1:]

    def target(key, info):
        elf = members[key]
        name, _, _, _, sec, off, _ = elf.sym[info >> 32]
        return (key, sec, off) if sec else resolve(name)

    root, sec, _ = resolve(root or ROOT)
    seen = set()
    pending = [(root, sec)]
    while pending:
        key, sec = pending.pop()
        if (key, sec) in seen:
            continue
        seen.add((key, sec))
        for _, info, _ in rels.get((key, sec), []):
            dk, ds, _ = target(key, info)
            require(0 < ds < len(members[dk].sh), "non-section target")
            pending.append((dk, ds))

    flat = []
    locs = Counter()
    native_data = 0
    for key, sec in seen:
        elf = members[key]
        alloc = elf.sh[sec]
        require(alloc[2] & 2 and not alloc[2] & 1, "non-allocated/writable input")
        if alloc[2] & 4:
            continue
        native_data += 1
        raw = elf.contents(sec)
        refs = rels.get((key, sec), [])
        if not refs:
            require(alloc[8] == 1, "flat data changed alignment")
            flat.append(raw)
            continue
        require(len(refs) == 1 and alloc[8] == 8
                and len(raw) == 24 and raw[:8] == bytes(8), "location layout")
        off, info, addend = refs[0]
        require(off == 0 and info & 0xffffffff == 1, "non-absolute path relocation")
        dk, ds, value = target(key, info)
        address = value + addend
        raw_path = members[dk].contents(ds)
        size, line, col = struct.unpack_from("<QII", raw, 8)
        require(0 <= address and address + size < len(raw_path)
                and raw_path[address + size] == 0, "path out of bounds")
        path = raw_path[address:address + size]
        require(path in (paths or (TRUNC, CORE)), "unexpected source path")
        locs[path, line, col] += 1
    if literal_required:
        require(flat.count(LITERAL) == 1, "precondition literal differs")
    return seen, native_data, locs, flat


def main():
    archive, candidate = map(Path, sys.argv[1:])
    require(hashlib.sha256(archive.read_bytes()).hexdigest() == ARCHIVE_SHA, "reference archive changed")
    with tempfile.TemporaryDirectory() as d:
        subprocess.run(["ar", "x", str(archive.resolve())], cwd=d, check=True)
        reference = {f.name: ELF(f.read_bytes(), 1) for f in Path(d).glob("*.o")}
        native = ELF(candidate.read_bytes(), 1)
        require(not native.undefined(), "Forge object contains undefined symbols")
        a, a_data, a_locs, _ = walk(reference)
        b, b_data, b_locs, b_flat = walk({"forge": native})
        require((len(a), a_data, len(a_locs)) == (68, 35, 32), "unexpected LLVM closure")
        require((len(b), b_data, len(b_locs)) == (69, 36, 32), "unexpected Forge closure")
        require(b_locs == a_locs + Counter({(TRUNC, 23, 22): 1}), "location identities or multiplicities differ")
        require(sorted(b_flat) == sorted([TRUNC + b"\0", CORE + b"\0", LITERAL]), "unexpected Forge literal input")
        require(all(("forge", sec) in b for sec, name in enumerate(native.names)
                    if name.startswith(".rodata.")), "unreachable Forge data")
        print("native relocation walk: 68 LLVM / 69 Forge sections; matching locations and message; exact Forge duplicate")


if __name__ == "__main__":
    main()
