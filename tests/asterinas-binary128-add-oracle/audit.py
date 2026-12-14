#!/usr/bin/env python3
"""Independent exact-input x86-64 object inventory and isolated static link.

For scratch qualification, not a compiler-origin detector. Review the capture and
the typed/wire-to-native mapping separately before pinning a Forge inventory.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile

ROOT = "__addtf3"
ROOTS = (ROOT, "__subtf3", "__multf3", "__divtf3", "__trunctfdf2",
         "__eqtf2", "__getf2", "__gttf2", "__letf2", "__lttf2", "__netf2", "__unordtf2")
ALLOC = 2
EXEC = 4
WRITE = 1
FUNC = 2
LOCAL = 0
GLOBAL = 1
WEAK = 2
ET_REL = 1
ET_EXEC = 2
RUST_LLD_SHA256 = "60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9"


def require(ok, why):
    if not ok:
        raise ValueError(why)


def sub(data, offset, size):
    require(0 <= offset <= len(data) and 0 <= size <= len(data) - offset,
            "ELF table outside file")
    return data[offset:offset + size]


def getstr(data, offset):
    require(offset < len(data), "ELF string outside table")
    end = data.find(b"\0", offset)
    require(end >= 0, "unterminated ELF string")
    return data[offset:end].decode("ascii")


def records(data, fmt):
    require(len(data) % struct.calcsize(fmt) == 0, "partial ELF entry")
    return list(struct.iter_unpack(fmt, data))


def digest(data):
    return hashlib.sha256(data).hexdigest()


class ELF:
    def __init__(self, data, kind):
        require(data.startswith(b"\x7fELF\x02\x01\x01"), "not little-endian ELF64")
        typ, machine, version, _, phoff, shoff, _, ehsize, phsize, phnum, shsize, shnum, shnames = (
            struct.unpack_from("<HHIQQQIHHHHHH", data, 16))
        require((typ, machine, version, ehsize, shsize) == (kind, 62, 1, 64, 64),
                "not the expected x86-64 ELF type")
        require(0 < shnames < shnum < 0xff00, "invalid or extended section numbering")
        if kind == ET_REL:
            require(not phnum, "relocatable object has program headers")
        else:
            require(phsize == 56 and 0 < phnum < 0xffff, "invalid program header table")
            for p in records(sub(data, phoff, phsize * phnum), "<II6Q"):
                require(p[0] not in (2, 3), "linked ELF has PT_DYNAMIC or PT_INTERP")
        self.data = data
        self.sh = records(sub(data, shoff, shnum * shsize), "<II4QII2Q")
        names = self.contents(shnames)
        self.names = [getstr(names, e[0]) for e in self.sh]
        require(not any(n.startswith((".llvmbc", ".llvm.lto", ".gnu.lto", ".llvmcmd"))
                        for n in self.names), "embedded compiler bitcode")
        symtabs = [i for i, s in enumerate(self.sh) if s[1] == 2]
        require(len(symtabs) == 1, "expected one native ELF symbol table")
        self.symtab = symtabs[0]
        self.sym = []
        tab = self.sh[self.symtab]
        require(tab[9] == 24 and 0 < tab[6] < shnum and self.sh[tab[6]][1] == 3, "invalid symbol table")
        strings = self.contents(tab[6])
        for n, info, vis, sec, value, size in records(self.contents(self.symtab), "<IBBHQQ"):
            require(sec < shnum or sec == 0xfff1, "unresolved/special symbol section")
            self.sym.append((getstr(strings, n), info >> 4, info & 15, vis & 3, sec, value, size))

    def contents(self, i):
        s = self.sh[i]
        return sub(self.data, s[4], s[5]) if s[1] != 8 else b""

    def section(self, i):
        return [i, self.names[i]]

    def roots(self, root=ROOT):
        return [s for s in self.sym if s[0] == root and s[4] != 0]

    def undefined(self):
        return sorted([n, b, t, vis] for n, b, t, vis, sec, _, _ in self.sym if n and sec == 0)

    def inventory(self):
        allocated = []
        definitions = []
        relocations = []
        for i, s in enumerate(self.sh):
            if s[2] & ALLOC:
                require(s[2] & (EXEC | WRITE) != (EXEC | WRITE), "writable executable section")
                allocated.append([self.section(i), s[1], s[2], s[5], s[8], digest(self.contents(i))])
        for n, b, t, vis, sec, value, size in self.sym:
            if n and 0 < sec < len(self.sh) and self.sh[sec][2] & ALLOC:
                definitions.append([n, b, t, vis, self.section(sec), value, size])
        for i, s in enumerate(self.sh):
            if s[1] not in (4, 9, 19):  # SHT_RELA / REL / RELR
                continue
            target = s[7]
            require(0 < target < len(self.sh), "relocation target section missing")
            if not self.sh[target][2] & ALLOC:
                continue
            require(s[1] == 4 and s[6] == self.symtab and s[9] == 24, "unsupported allocated relocation encoding")
            for offset, info, addend in records(self.contents(i), "<QQq"):
                require(offset < self.sh[target][5] and info >> 32 < len(self.sym),
                        "invalid allocated relocation target")
                n, b, t, vis, sec, value, size = self.sym[info >> 32]
                # STT_SECTION often has no symbol name, but the index, flags,
                # addend and data hash keep that attribution unambiguous.
                destination = self.section(sec) if 0 < sec < len(self.sh) else sec
                relocations.append([self.section(target), offset, info & 0xffffffff, addend,
                                    n, b, t, vis, destination, value, size])
        return {"sha256": digest(self.data), "allocated": allocated,
                "definitions": sorted(definitions), "undefined": self.undefined(),
                "relocations": relocations}


def snapshot(provider, inputs, root=ROOT):
    require(provider in inputs, "selected provider isn't a link input")
    require(len({p.name for p in inputs}) == len(inputs), "duplicate link input basenames")
    objects = [(p.name, p.read_bytes()) for p in inputs]
    inventory = {}
    exports = {}
    undefs = set()
    definitions = {}
    graph = {}
    for name, data in objects:
        elf = ELF(data, ET_REL)
        for symbol in elf.roots(root):
            require(name not in exports, "duplicate root in one object")
            exports[name] = symbol
            require(0 < symbol[4] < len(elf.sh) and elf.sh[symbol[4]][2] & EXEC,
                    "root is not in an executable section")
        inventory[name] = elf.inventory()
        for n, b, typ, _, sec, _, _ in elf.sym:
            if n and b in (GLOBAL, WEAK):
                if sec:
                    require(n == root or n not in definitions, f"competing definition of {n}")
                    definitions[n] = (name, typ, sec)
                else:
                    require(n not in ("_GLOBAL_OFFSET_TABLE_",), "unexpected implicit GOT dependency")
                    undefs.add(n)
        # A relocation from a named function to another function can expose
        # accidental direct recursion. Non-relocated branches and indirect
        # control flow still need independent disassembly/typed-MIR review.
        for src, offset, kind, _, target, bind, typ, _, dest, _, _ in inventory[name]["relocations"]:
            if kind not in (2, 4) or not elf.sh[src[0]][2] & EXEC or not target:
                continue
            owners = [n for n, _, t, _, sec, start, size in elf.sym
                      if n and t == FUNC and sec == src[0] and start <= offset < start + size]
            if len(owners) == 1:
                graph.setdefault((name, owners[0]), []).append((target, bind, typ, dest))
    require(list(exports) == [provider.name], f"missing or competing {root} provider")
    _, bind, typ, _, _, _, size = exports[provider.name]
    require(bind in (GLOBAL, WEAK) and typ == FUNC and size > 0,
            "root isn't a native externally linkable function")
    # No reference may depend on a system linker library, weak undefined
    # symbol, or on an object that is not part of this checked input set.
    require(undefs <= definitions.keys(), "unresolved symbols: " + ", ".join(sorted(undefs - definitions.keys())))
    edges = {}
    for owner, refs in graph.items():
        for target, bind, typ, dest in refs:
            if bind == LOCAL and typ == FUNC and isinstance(dest, list):
                edges.setdefault(owner, []).append((owner[0], target))
            elif target in definitions and definitions[target][1] == FUNC:
                edges.setdefault(owner, []).append((definitions[target][0], target))
    visiting = set()
    done = set()

    def visit(node):
        require(node not in visiting, f"recursive executable relocation through {node[1]}")
        if node in done:
            return
        visiting.add(node)
        for callee in edges.get(node, ()):
            visit(callee)
        visiting.remove(node)
        done.add(node)

    for node in edges:
        visit(node)
    return objects, {"format": 1, "root": root, "provider": provider.name,
                     "order": [name for name, _ in objects], "objects": inventory}


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--root", choices=ROOTS, default=ROOT, help="selected freestanding scalar helper")
    ap.add_argument("--provider", required=True, type=Path)
    ap.add_argument("--expected", type=Path, help="independently reviewed exact input inventory")
    ap.add_argument("--rust-lld", type=Path, help="absolute pinned linker path; requires --expected and --output")
    ap.add_argument("--musl-loader", nargs=2, metavar=("LOADER", "LIBDIR"), type=Path,
                    help="optional explicit musl loader and runtime path for host testing")
    ap.add_argument("--output", type=Path, help="new executable path; existing files are never replaced")
    ap.add_argument("inputs", nargs="+", type=Path)
    a = ap.parse_args()
    objects, inventory = snapshot(a.provider, a.inputs, a.root)
    if a.expected:
        require(json.loads(a.expected.read_text()) == inventory, "exact object or relocation inventory mismatch")
    if a.rust_lld or a.output or a.musl_loader:
        require(a.expected and a.rust_lld and a.rust_lld.is_absolute() and a.output,
                "link requires --expected, absolute --rust-lld and --output")
        require(digest(a.rust_lld.read_bytes()) == RUST_LLD_SHA256, "unexpected pinned rust-lld hash")
        loader = []
        if a.musl_loader:
            require(all(p.is_absolute() for p in a.musl_loader), "loader and library paths must be absolute")
            loader = [a.musl_loader[0], "--library-path", a.musl_loader[1]]
        require(not os.path.lexists(a.output), "output already exists")
        with tempfile.TemporaryDirectory(prefix=".quad-link-", dir=a.output.resolve().parent) as directory:
            work = Path(directory)
            (work / "inputs").mkdir()
            for name, data in objects:
                (work / "inputs" / name).write_bytes(data)
            names = [f"inputs/{name}" for name, _ in objects]
            result = subprocess.run(
                [*loader, a.rust_lld, "-flavor", "gnu", "-nostdlib", "-static", "--no-undefined",
                 "--gc-sections", "-e", "_start", f"--trace-symbol={a.root}", *names, "-o", "isolated.elf"],
                cwd=work, check=True, text=True, stdout=subprocess.PIPE, env={"LC_ALL": "C"})
            trace = [line for line in result.stdout.splitlines()
                     if line.endswith(f"definition of {a.root}")]
            require(trace == [f"inputs/{a.provider.name}: definition of {a.root}"], "wrong final root provider trace")
            image = ELF((work / "isolated.elf").read_bytes(), ET_EXEC)
            require(not image.undefined() and len(image.roots(a.root)) == 1, "unresolved or missing root in executable")
            os.link(work / "isolated.elf", a.output)
            inventory["link"] = {"sha256": digest(image.data), "root_trace": trace[0]}
    print(json.dumps(inventory, indent=2, sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, struct.error, subprocess.CalledProcessError) as error:
        raise SystemExit(f"quad ELF audit refused: {error}") from None
