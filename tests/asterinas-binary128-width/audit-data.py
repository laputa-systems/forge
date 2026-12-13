#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Compare exact reachable caller/diagnostic data against the pinned LLVM archive."""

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


def main():
    root, rlib, candidate = sys.argv[1:]
    rlib, candidate = Path(rlib).resolve(), Path(candidate)
    audit.require(root in ("__extenddftf2", "__extendsftf2", "__trunctfsf2"), "unreviewed root")
    audit.ROOT = root
    widen = root != "__trunctfsf2"
    if widen:
        audit.TRUNC = audit.TRUNC.replace(b"trunc.rs", b"extend.rs")
        audit.LITERAL = audit.LITERAL.replace(b"unchecked_shr", b"unchecked_shl")
    archive_sha = hashlib.sha256(rlib.read_bytes()).hexdigest()
    audit.require(archive_sha == audit.ARCHIVE_SHA, "reference archive changed")
    with tempfile.TemporaryDirectory() as d:
        subprocess.run(["ar", "x", str(rlib)], cwd=d, check=True)
        ref = {f.name: audit.ELF(f.read_bytes(), 1) for f in Path(d).glob("*.o")}
        native = audit.ELF(candidate.read_bytes(), 1)
        audit.require(not native.undefined(), "candidate has undefined symbols")
        a, a_data, a_locs, _ = audit.walk(ref)
        b, b_data, b_locs, b_flat = audit.walk({"forge": native})
        expected = {"__extenddftf2": (39, 15, 12), "__extendsftf2": (38, 15, 12),
                    "__trunctfsf2": (67, 35, 32)}[root]
        audit.require((len(a), a_data, len(a_locs)) == expected, "reference has changed")
        # LLVM interns the identity-equal trunc.rs:23:22; Forge retains both.
        duplicate = Counter() if widen else Counter({(audit.TRUNC, 23, 22): 1})
        audit.require(b_locs == a_locs + duplicate, "caller locations or multiplicities differ")
        audit.require(sorted(b_flat) == sorted([audit.TRUNC + b"\0", audit.CORE + b"\0", audit.LITERAL]),
                      "unexpected Forge literal input")
        audit.require(all(("forge", sec) in b for sec, name in enumerate(native.names)
                          if name.startswith(".rodata.")), "unreachable Forge read-only data")
        print(f"{root}: {len(a)} LLVM / {len(b)} Forge reachable sections, "
              f"{a_data} LLVM / {b_data} Forge data, caller locations and diagnostic match")


if __name__ == "__main__":
    main()
