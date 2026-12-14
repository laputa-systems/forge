#!/usr/bin/env python3
"""Qualify the linked quad-add fixture's directly reachable native code."""
import argparse
from collections import Counter
import json
import os
from pathlib import Path
import re
import struct
import subprocess

from audit import ALLOC, ELF, ET_EXEC, EXEC, FUNC, ROOT, ROOTS, WRITE, digest, require, sub

INSN = re.compile(r"^\s*([0-9a-f]+):\s*(\S+)(?:\s+(.*))?$")
TARGET = re.compile(r"^([0-9a-f]+)(?:\s+<[^>]+>)?$")
TERMINAL = {"ret", "retq", "jmp", "jmpq", "ud2", "int3", "hlt"}
PADDING = {"nop", "nopl", "nopw", "xchg"}
PREFIX = {"addr32", "bnd", "cs", "data16", "notrack", "rep", "repz", "repnz", "rex", "rex.W"}


def inspect(path, root=ROOT, inline_data=()):
    elf = ELF(path.read_bytes(), ET_EXEC)
    require(not elf.undefined(), "linked image has undefined symbols")
    rows = [p for p in elf.sym if p[2] == FUNC and 0 < p[4] < len(elf.sh) and p[6]]
    names = {s[0]: s for s in rows}
    require(len(elf.roots(root)) == 1 and root in names, "missing or competing linked root")
    functions = {}
    for name, _, _, _, sec, start, size in rows:
        if elf.sh[sec][2] & EXEC:
            functions.setdefault(start, []).append((name, sec, size))
    require(names[root][5] in functions, "linked root is not executable")
    active, done = set(), {}
    literal_ranges = {}
    for function, off, hex_bytes in inline_data:
        require(sum(row[0] == function for row in rows) == 1 and function not in literal_ranges,
                "unknown or duplicate inline-data function")
        sym = names[function]
        _, _, _, _, sec, start, size = sym
        require(functions.get(start) == [(function, sec, size)], "inline data needs one unambiguous executable owner")
        offset, payload = int(off, 0), bytes.fromhex(hex_bytes)
        require(0 < offset < size and 0 < len(payload) <= 64 and offset + len(payload) == size,
                "inline data must be a small exact function tail")
        section = elf.sh[sec]
        require(not section[2] & WRITE, "inline data section is writable")
        require(sub(elf.contents(sec), start + offset - section[3], len(payload)) == payload,
                "inline data literal bytes differ")
        require(not any(start + offset <= addr < start + size for addr in functions),
                "inline data overlaps a function entry")
        literal_ranges[function] = (start + offset, start + size)
    used_literals = set()

    def data_ref(address):
        owners = [i for i, t in enumerate(elf.sh)
                  if (t[2] & (ALLOC | EXEC)) == ALLOC and t[3] <= address < t[3] + t[5]]
        if len(owners) == 1:
            sec = owners[0]
            return elf.names[sec], address - elf.sh[sec][3]
        return None

    def walk(start):
        require(start not in active, f"recursive linked control flow to 0x{start:x}")
        if start in done:
            return
        active.add(start)
        options = functions.get(start, [])
        require(len(options) == 1, f"unknown or ambiguous linked executable target 0x{start:x}")
        name, sec, size = options[0]
        section = elf.sh[sec]
        stop = start + size
        body = sub(elf.contents(sec), start - section[3], size)
        code_stop = literal_ranges.get(name, (stop, stop))[0]
        edges, branches, rip, immediates = [], [], [], []
        text = subprocess.check_output(
            ["objdump", "-d", "-z", "-w", "--no-show-raw-insn", f"--start-address={start}",
             f"--stop-address={code_stop}", "--", path], text=True, env={**os.environ, "LC_ALL": "C"})
        decoded = {}
        for line in text.splitlines():
            m = INSN.match(line)
            if not m:
                continue
            addr, op, args = int(m[1], 16), m[2], m[3] or ""
            require(start <= addr < code_stop and addr not in decoded, f"{name}: invalid instruction address")
            while op in PREFIX and args:
                parts = args.split(maxsplit=1)
                op, args = parts[0], parts[1] if len(parts) == 2 else ""
            require(op not in {"(bad)", ".byte", ".word", ".long", "lcall", "ljmp", "xbegin", "xend"}
                    and not op.startswith("iret"), f"{name}: unrecognized control flow {op}")
            decoded[addr] = op
            operands, _, comment = args.partition("#")
            operands = operands.strip()
            if op.startswith(("call", "j", "loop")):
                target = TARGET.fullmatch(operands)
                require(target is not None, f"{name}+0x{addr-start:x}: indirect/unknown transfer")
                dest = int(target[1], 16)
                require(not any(lo <= dest < hi for lo, hi in literal_ranges.values()),
                        f"{name}: control transfer into declared data")
                if start <= dest < code_stop:
                    require(not op.startswith("call"), f"{name}: intra-function call/recursion")
                    branches.append((addr - start, dest - start))
                else:
                    require(op.startswith("call") or op in {"jmp", "jmpq"},
                            f"{name}: cross-function conditional transfer")
                    walk(dest)
                    edges.append((addr - start, op, functions[dest][0][0]))
            if "%rip" in operands:
                target = comment.strip().split(maxsplit=1)
                address = int(target[0], 16) if target else None
                owner = data_ref(address) if address is not None else None
                if not owner and name in literal_ranges:
                    lo, hi = literal_ranges[name]
                    if address == lo and op == "lea":
                        used_literals.add(name)
                        owner = f"inline-data:{name}", address - start
                require(owner, f"{name}+0x{addr-start:x}: unresolved RIP-relative data owner")
                rip.append((addr - start, *owner))
            # An address-sized immediate in a linked data section is only a
            # hint; prove its identity with exact pre-link relocation evidence.
            for value in re.findall(r"\$0x([0-9a-f]+)", operands):
                owner = data_ref(int(value, 16))
                if owner:
                    immediates.append((addr - start, *owner))
        require(start in decoded, f"{name}: no bytes decoded at function start")
        require(all(start + dest in decoded for _, dest in branches),
                f"{name}: branch to a non-instruction boundary")
        tail = next((op for op in reversed(decoded.values()) if op not in PADDING), None)
        require(tail in TERMINAL, f"{name}: unproved fallthrough ({tail})")
        done[start] = {"function": name, "sha256": digest(body), "transfers": edges, "branches": branches,
                       "rip-relative-data": rip, "data-looking-immediates": immediates}
        active.remove(start)

    walk(names[root][5])
    require(used_literals == literal_ranges.keys(), "unused inline data declaration")
    return {"format": 1, "image-sha256": digest(elf.data),
            "functions": sorted(done.values(), key=lambda row: row["function"])}


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--root", choices=ROOTS, default=ROOT, help="selected freestanding scalar helper")
    ap.add_argument("--inline-data", nargs=3, action="append", default=[], metavar=("FUNCTION", "OFFSET", "HEX"),
                    help="independently reviewed fixed read-only bytes at the end of one function")
    ap.add_argument("--require-edge", nargs=3, action="append", default=[], metavar=("FROM", "TO", "COUNT"))
    ap.add_argument("--expected", type=Path, help="independent reviewed inventory")
    ap.add_argument("elf", type=Path)
    a = ap.parse_args()
    result = inspect(a.elf, a.root, a.inline_data)
    calls = Counter((row["function"], target)
                    for row in result["functions"] for _, _, target in row["transfers"])
    for caller, callee, count in a.require_edge:
        require(int(count) > 0 and calls[caller, callee] == int(count),
                f"wrong retained edge count {caller} -> {callee}: {calls[caller, callee]}")
    rendered = json.dumps(result, indent=2, sort_keys=True)
    if a.expected:
        require(json.loads(rendered) == json.loads(a.expected.read_text()), "linked inventory mismatch")
    print(rendered)


if __name__ == "__main__":
    try:
        main()
    except (OSError, OverflowError, ValueError, struct.error, subprocess.CalledProcessError) as error:
        raise SystemExit(f"quad linked audit refused: {error}") from None
