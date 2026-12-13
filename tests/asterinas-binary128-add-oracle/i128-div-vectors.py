"""Exact integer expectations for the freestanding division helper ABIs."""
import random
import struct
import sys
from pathlib import Path

MASK = (1 << 128) - 1
SIGN = 1 << 127
LO = (1 << 64) - 1


def signed(raw):
    return raw - (1 << 128) if raw & SIGN else raw


def result(symbol, a, b):
    if symbol == "__udivti3":
        return a // b
    if symbol == "u128-remainder":
        return a % b
    n, d = map(signed, (a, b))
    q = abs(n) // abs(d)
    q = -q if (n < 0) != (d < 0) else q
    return (q if symbol == "__divti3" else n - d * q) & MASK


def main():
    rng = random.Random(0x5b7b37ae)
    landmarks = sorted({
        (sgn * ((1 << bit) + adj)) & MASK
        for bit in (0, 1, 7, 15, 31, 32, 63, 64, 65, 95, 96, 126, 127)
        for adj in (-2, -1, 0, 1, 2)
        for sgn in (-1, 1)
    })
    pairs = {(a, b) for a in landmarks for b in landmarks if b}
    for _ in range(16000):
        n = rng.getrandbits(rng.randrange(129))
        d = rng.getrandbits(rng.randrange(1, 129)) or 1
        if rng.getrandbits(1):
            # Construct neighbors of exact quotients, stressing correction cases.
            q = rng.getrandbits(rng.randrange(129 - d.bit_length()))
            n = (q * d + rng.choice((-1, 0, 1, d - 1))) & MASK
        for sn, sd in ((1, 1), (-1, 1), (1, -1), (-1, -1)):
            pairs.add(((n * sn) & MASK, (d * sd) & MASK))
    root = Path(sys.argv[1])
    for sym in ("__divti3", "__modti3", "__udivti3", "u128-remainder"):
        with (root / (sym + ".bin")).open("xb") as fd:
            for a, b in sorted(pairs):
                value = result(sym, a, b)
                fd.write(struct.pack("<6Q", a & LO, a >> 64, b & LO, b >> 64, value & LO, value >> 64))
    print(len(pairs))


if __name__ == "__main__":
    main()
