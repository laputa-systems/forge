#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Walk both exact providers' native relocations and compare location identities."""
from collections import Counter
import hashlib
import importlib.util
from pathlib import Path
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
path = Path(__file__).resolve().parent.parent / "asterinas-binary128-narrow/audit-data.py"
spec = importlib.util.spec_from_file_location("narrow_audit", path)
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)

PATH = b"/work/tc09/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins/src/float/conv.rs"
ROOTS = {
    "__floatditf": (26, [(33, 9), (55, 9), (76, 24), (76, 48)]),
    "__floatunditf": (14, [(33, 9), (55, 9)]),
}


def main():
    root, archive, candidate = sys.argv[1:]
    archive, candidate = Path(archive).resolve(), Path(candidate).resolve()
    sectors, locations = ROOTS[root]
    audit.require(hashlib.sha256(archive.read_bytes()).hexdigest() == audit.ARCHIVE_SHA, "reference archive changed")
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run(["ar", "x", str(archive)], cwd=tmp, check=True)
        ref = {f.name: audit.ELF(f.read_bytes(), 1) for f in Path(tmp).glob("*.o")}
        forge = audit.ELF(candidate.read_bytes(), 1)
        audit.require(not forge.undefined(), "candidate has undefined symbols")
        options = dict(root=root, paths=(PATH,), literal_required=False)
        a, nr_ref, ref_locs, _ = audit.walk(ref, **options)
        b, nr_forge, forge_locs, forge_flat = audit.walk({"forge": forge}, **options)
        want_locs = Counter((PATH, line, col) for line, col in locations)
        audit.require((len(a), nr_ref, ref_locs) == (sectors, len(want_locs) + 1, want_locs),
                      "pinned reference changed")
        audit.require(forge_locs == ref_locs + Counter({(PATH, 55, 9): 1}) and forge_flat == [PATH + b"\0"],
                      "Forge caller locations or literals differ")
        audit.require(nr_forge == nr_ref + 1 and all(("forge", i) in b for i, name in enumerate(forge.names)
                                                if name.startswith(".rodata.")),
                      "extra or unreachable Forge data")
        print(f"{root}: {len(a)} LLVM / {len(b)} Forge sections, {nr_ref} LLVM / {nr_forge} Forge exact local read-only records")


if __name__ == "__main__":
    main()
