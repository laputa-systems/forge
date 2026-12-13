"""Stand-alone integer-ratio binary128 division oracle, round to nearest/even."""
from collections import Counter
from pathlib import Path
import random
import struct
import sys

SIGN = 1 << 127
SIG = 1 << 112
INF = 0x7fff << 112
QUIET = 1 << 111
BIAS = 16383
LOW_NORMAL = 1 - BIAS


def unpack(value):
    exp, fraction = divmod(value, SIG)
    return (fraction | SIG, exp - BIAS - 112) if exp else (fraction, LOW_NORMAL - 112)


def nearest(n, d, shift):
    if shift < 0:
        d <<= -shift
    else:
        n <<= shift
    q, r = divmod(n, d)
    return q + (2 * r > d or (2 * r == d and q & 1))


def expected(a, b):
    sign = (a ^ b) & SIGN
    aa, bb = a & (SIGN - 1), b & (SIGN - 1)
    if aa > INF:
        return a | QUIET
    if bb > INF:
        return b | QUIET
    if aa == bb and aa in (0, INF):
        return INF | QUIET
    if aa == INF or bb == 0:
        return sign | INF
    if bb == INF or aa == 0:
        return sign
    n, en = unpack(aa)
    d, ed = unpack(bb)
    ratio_exp = n.bit_length() - d.bit_length()
    below_power = n < (d << ratio_exp) if ratio_exp >= 0 else (n << -ratio_exp) < d
    if below_power:
        ratio_exp -= 1
    exponent = en - ed + ratio_exp
    if exponent > BIAS:
        return sign | INF
    if exponent < LOW_NORMAL:
        return sign | nearest(n, d, en - ed - (LOW_NORMAL - 112))
    mantissa = nearest(n, d, 112 - ratio_exp)
    if mantissa == 2 * SIG:
        exponent += 1
        mantissa >>= 1
    return sign | ((exponent + BIAS) * SIG + mantissa - SIG)


def main():
    rng = random.Random(0x5b7b37ae + ord("/"))
    cases = Counter()
    with Path(sys.argv[1]).open("xb") as out:
        def take(group, a, b):
            raw = [a, b, expected(a, b)]
            mask = (1 << 64) - 1
            out.write(struct.pack("<6Q", *(word for v in raw for word in (v & mask, v >> 64))))
            cases[group] += 1

        one = BIAS * SIG
        edge = [0, 1, 2, 3, SIG-2, SIG-1, SIG, SIG+1, one-1, one, one+1,
                INF-SIG, INF-2, INF-1, INF, INF|1, INF|(1<<80), INF|QUIET, INF|QUIET|0x2345]
        edge += [a | SIGN for a in edge]
        for a in edge:
            for b in edge:
                take("signed edges and nonfinite", a, b)

        for exp in range(1, 0x7fff):
            a = exp * SIG | ((exp * 0x3779aa1) & (SIG - 1))
            take("all finite normal exponent bands", a, one - (exp % 13) + 6)
            take("all finite normal exponent bands", a | SIGN, a ^ (exp & 1))
        for k in range(113):
            # Half-min-subnormal ties and adjacent values, crossing all
            # subnormal leading bits and both round-even parities.
            x = (1 << k) if k < 112 else SIG
            for delta in (-1, 0, 1):
                for sign in (0, SIGN):
                    take("subnormal half ties", (x + delta) | sign, one + SIG)
                    take("near normal/subnormal boundary", (2 * SIG + x + delta) | sign, one + SIG)
        for _ in range(8192):
            take("arbitrary bits", rng.getrandbits(128), rng.getrandbits(128))
        for _ in range(8192):
            x = rng.randrange(1, 0x7fff)
            y = max(1, min(0x7ffe, x + rng.randrange(-125, 126)))
            take("near exponents", x * SIG | rng.getrandbits(112), y * SIG | rng.getrandbits(112))
    for name, count in cases.items():
        print(f"{name}: {count}")
    print(f"total: {sum(cases.values())}")


if __name__ == "__main__":
    main()
