"""Independent staged binary128 integer-power oracle (no host floating point)."""
import random
import struct
import sys
from pathlib import Path

from runpy import run_path
from types import SimpleNamespace
div = SimpleNamespace(**run_path(str(Path(__file__).with_name("div-vectors.py"))))

SIGN, SIG, INF, QUIET, BIAS = div.SIGN, div.SIG, div.INF, div.QUIET, div.BIAS
ONE = BIAS * SIG


def multiply(a, b):
    aa, bb = a & (SIGN - 1), b & (SIGN - 1)
    sign = (a ^ b) & SIGN
    if aa > INF:
        return a | QUIET
    if bb > INF:
        return b | QUIET
    if aa == INF or bb == INF:
        return INF | QUIET if not aa or not bb else sign | INF
    if not aa or not bb:
        return sign
    an, ae = div.unpack(aa)
    bn, be = div.unpack(bb)
    product = an * bn
    high_bit = product.bit_length() - 1
    exp = high_bit + ae + be
    if exp > BIAS:
        return sign | INF
    if exp < div.LOW_NORMAL:
        return sign | div.nearest(product, 1, ae + be - (div.LOW_NORMAL - 112))
    rounded = div.nearest(product, 1, 112 - high_bit)
    bits = (exp + BIAS - 1) * SIG + rounded
    return sign | min(bits, INF)


def expected(a, exponent):
    # This routine deliberately rounds every square and product separately.
    factors = abs(exponent)
    result = ONE
    while factors:
        if factors & 1:
            result = multiply(result, a)
        factors >>= 1
        if factors:
            a = multiply(a, a)
    return div.expected(ONE, result) if exponent < 0 else result


def main():
    rng = random.Random(0x5b7b37ae ^ 0x706f7769)
    exponents = sorted(set(range(-33, 34)) | {
        sign * ((1 << k) + delta)
        for k in range(1, 32) for delta in (-1, 0, 1) for sign in (-1, 1)
        if -(1 << 31) <= sign * ((1 << k) + delta) < (1 << 31)
    })
    bases = {
        sign | (center + delta)
        for sign in (0, SIGN)
        for center in (0, SIG, 2 * SIG, ONE // 2, ONE - SIG, ONE, ONE + SIG, INF)
        for delta in range(-4, 5)
        if 0 <= center + delta < SIGN
    } | {sign | INF | payload for sign in (0, SIGN) for payload in
         (QUIET, QUIET + 1, QUIET - 1, SIG - 1, 1 << 79, 17)}
    pairs = {(a, e) for a in bases for e in exponents}
    for _ in range(12000):
        # Bound initial magnitude near unity on half of samples to expose staged rounding.
        center = rng.choice((ONE - SIG, ONE, ONE + SIG))
        a = center + rng.randint(-(1 << 105), 1 << 105) if rng.getrandbits(1) else rng.getrandbits(127)
        a |= rng.getrandbits(1) << 127
        pairs.add((a, rng.choice(exponents) if rng.getrandbits(1) else rng.randint(-2**31, 2**31 - 1)))
    mask = (1 << 64) - 1
    with Path(sys.argv[1]).open("xb") as out:
        for a, e in sorted(pairs):
            w = expected(a, e)
            # Deliberate poisoned upper carrier ignored by C call with signed i32.
            out.write(struct.pack("<QQQQQQ", a & mask, a >> 64, e & ((1 << 32) - 1),
                                  0x87654321abcdef00, w & mask, w >> 64))
    print(len(pairs))


if __name__ == "__main__":
    main()
