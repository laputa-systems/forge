import re
import subprocess
import sys

exe=sys.argv[1]
raw=subprocess.check_output(["objdump","-dC","--no-show-raw-insn",exe],text=True)
symbols={}
blocks={}
current=None
for line in raw.splitlines():
    head=re.fullmatch(r"([0-9a-f]+) <(.*)>:",line)
    if head:
        current=int(head[1],16)
        symbols[current]=head[2]
        blocks[current]=[]
    elif current is not None:
        op=re.match(r"\s*[0-9a-f]+:\s+(callq?|jmpq?)\s+(\S+)",line)
        if op:
            blocks[current].append((op[1],op[2]))
names={name: addr for addr,name in symbols.items()}
roots=tuple(names[name] for name in ("memcpy","memmove","memset","memcmp","strlen"))
done=set()
visiting=set()
def visit(addr):
    assert addr not in visiting, f"recursive provider route to {symbols[addr]}"
    if addr in done:
        return
    visiting.add(addr)
    for op,target in blocks[addr]:
        assert not target.startswith("*"), f"indirect {op} in {symbols[addr]}"
        dest=int(target,16)
        if dest not in blocks:
            assert op.startswith("jmp"), f"unresolved {op} in {symbols[addr]}"
            continue # jump within the same body
        if dest==addr and op.startswith("jmp"):
            continue
        visit(dest)
    visiting.remove(addr)
    done.add(addr)

for root in roots:
    visit(root)
if sys.argv[2]=="closure":
    assert any("compare_bytes::{closure#3}" in symbols[addr] for addr in done)
assert not subprocess.check_output(["nm","-u",exe],text=True).strip()
header=subprocess.check_output(["readelf","-lWd",exe],text=True)
assert not re.search(r"\b(INTERP|NEEDED)\b",header)
print(f"{len(done)} reachable provider bodies; no recursive or indirect calls, undefined symbols, or dynamic loader")
