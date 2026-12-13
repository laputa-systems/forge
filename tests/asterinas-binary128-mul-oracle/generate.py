#!/usr/bin/env python3
"""Independent binary128 product: multiply exact integers, scale, round once."""
from pathlib import Path
import random
import struct

BITS = 112
HIDDEN = 1 << BITS
BIAS = 16383
EMIN = 1 - BIAS
EMAX = BIAS
INF = 0x7fff << BITS
QUIET = HIDDEN >> 1
SIGN = 1 << 127
MASK = (1 << 64) - 1


def finite(raw):
    e, m = divmod(raw, HIDDEN)
    if e:
        return HIDDEN | m, e - BIAS - BITS
    return m, EMIN - BITS


def rounded_at(value, shift):
    if shift <= 0:
        return value << -shift
    if shift > value.bit_length():
        return 0
    half = 1 << (shift - 1)
    whole, fraction = divmod(value, half << 1)
    return whole + (fraction > half or (fraction == half and whole & 1))


def product(a, b):
    sign = (a ^ b) & SIGN
    ap, bp = a & (SIGN - 1), b & (SIGN - 1)
    if ap > INF:
        return a | QUIET
    if bp > INF:
        return b | QUIET
    if ap == INF or bp == INF:
        return INF | QUIET if not ap or not bp else sign | INF
    if not ap or not bp:
        return sign
    av, ae = finite(ap)
    bv, be = finite(bp)
    integer, power = av * bv, ae + be
    e = max(EMIN, integer.bit_length() - 1 + power)
    q = rounded_at(integer, e - BITS - power)
    if q >= HIDDEN << 1:
        assert q == HIDDEN << 1
        q >>= 1
        e += 1
    if e > EMAX:
        return sign | INF
    return sign | q if q < HIDDEN else sign | ((e + BIAS) << BITS) | (q - HIDDEN)


def raw(e, frac=0, neg=False):
    assert 0 <= e <= 0x7fff and 0 <= frac < HIDDEN
    return (e << BITS) | frac | (SIGN if neg else 0)


def vectors():
    edges = [0, 1, 2, 3, HIDDEN - 2, HIDDEN - 1, HIDDEN, HIDDEN + 1,
             raw(BIAS - 1), raw(BIAS - 1, 1), raw(BIAS), raw(BIAS, 1),
             raw(BIAS, QUIET), raw(BIAS + 1), INF - 2, INF - 1, INF,
             INF + 1, INF + QUIET, INF + HIDDEN - 1]
    signed = edges + [SIGN | v for v in edges]
    for a in signed:
        for b in signed:
            yield a, b
    # Exactly half, below and above by one representable multiplier ULP,
    # for both ties-to-even parities and widely spaced subnormal significands.
    half = raw(BIAS - 1)
    for bit in range(112):
        for delta in (0, 1, 2):
            a = (1 << bit) | delta
            for b in (half - 1, half, half + 1):
                for negate in (0, SIGN):
                    yield a | negate, b
    # Exercise every non-special exponent and both sides of the 2.0
    # normalization boundary. The opposing exponent keeps paired products
    # finite and also covers underflow and overflow at selected shifts.
    for e in range(1, 0x7fff):
        a = raw(e, (e * 0xabce9 + (e << 53)) % HIDDEN, bool(e & 1))
        yield a, raw(BIAS - 1, HIDDEN - 1)
        yield a, raw(BIAS + 1, QUIET)
        partner = min(0x7ffe, max(1, 2 * BIAS - e))
        yield a, raw(partner, HIDDEN - 1 if e & 1 else 3, not e & 2)
    rng = random.Random(0x128f00d)
    for _ in range(32768):
        yield rng.getrandbits(128), rng.getrandbits(128)
    for e in (1, 2, 3, 0x7ffc, 0x7ffd, 0x7ffe):
        for _ in range(1024):
            yield raw(e, rng.getrandbits(BITS), bool(rng.getrandbits(1))), raw(
                BIAS + rng.randrange(-3, 4), rng.getrandbits(BITS), bool(rng.getrandbits(1)))


if __name__ == "__main__":
    with Path("vectors.bin").open("wb") as out:
        count = 0
        for count, (a, b) in enumerate(vectors(), 1):
            result = product(a, b)
            out.write(struct.pack("<6Q", a & MASK, a >> 64, b & MASK, b >> 64, result & MASK, result >> 64))
    print(count)
