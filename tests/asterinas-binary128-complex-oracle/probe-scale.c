/* SPDX-License-Identifier: MIT OR Apache-2.0 */
#include <stdint.h>

typedef __uint128_t U;
#define ONE ((U)1)
#define HIDDEN (ONE << 112)
#define FRAC (HIDDEN - 1)
#define SIGN (ONE << 127)
#define INF ((U)32767 << 112)
extern U scale(U, int) __asm__(ORIGINAL_SCALE);
extern long emit_result(const void *, unsigned long);

static U oracle(U x, int n) {
    U f = x & FRAC;
    unsigned e = (unsigned)(x >> 112) & 32767;
    if (e == 32767 || !(e || f)) return x;
    if (e) f |= HIDDEN;
    int64_t be = (int64_t)(e ? e : 1) + n;
    while ((f & HIDDEN) == 0) {
        f <<= 1;
        --be;
    }
    if (be >= 32767) return (x & SIGN) | INF;
    if (be > 0) return (x & SIGN) | ((U)be << 112) | (f & FRAC);
    if (be < -112) return x & SIGN;
    unsigned s = (unsigned)(1 - be);
    U q = f >> s;
    U half = ONE << (s - 1);
    U tail = f & ((ONE << s) - 1);
    return (x & SIGN) | (q + (tail > half || (tail == half && (q & 1))));
}

static uint64_t next(void) {
    static uint64_t s = UINT64_C(0x99ed85684487f363);
    s ^= s << 13; s ^= s >> 7; s ^= s << 17;
    return s;
}
static U random_bits(void) {
    U hi = next();
    return (hi << 64) | next();
}
static int test(U x, int n) {
#ifdef WRONG_SCALE
    const int adjust = n < INT32_MAX;
#else
    const int adjust = 0;
#endif
    return scale(x, n + adjust) == oracle(x, n) ? 0 : 7;
}

int fixture(void) {
    const U special[] = {0, 1, 2, FRAC, HIDDEN, HIDDEN + 1, HIDDEN + 3,
                          2 * HIDDEN - 1, (U)16383 << 112, INF - 1, INF};
    const int shifts[] = {INT32_MIN, -65536, -32768, -16495, -16494, -16493,
                          -16383, -16382, -114, -113, -112, -2, -1, 0, 1, 2,
                          112, 113, 16382, 16383, 16384, 32765, 32766, 65536,
                          INT32_MAX};
    for (unsigned i = 0; i < sizeof(special) / sizeof(*special); ++i)
        for (unsigned j = 0; j < sizeof(shifts) / sizeof(*shifts); ++j)
            for (unsigned sign = 0; sign < 2; ++sign)
                if (test(special[i] | ((U)sign << 127), shifts[j])) return 7;
    for (unsigned i = 0; i < 262144; ++i) {
        U x = random_bits();
        int e = (int)((x >> 112) & 32767);
        if (e == 32767) { x ^= HIDDEN; --e; }
        int wiggle = (int)(next() % 257) - 128;
        int n;
        switch (i & 3) {
            case 0: n = 1 - e + wiggle; break;
            case 1: n = 32767 - e + wiggle; break;
            case 2: n = (int)(next() % 65537) - 32768; break;
            default: n = wiggle; break;
        }
        if (test(x, n)) return 7;
    }
    /* Raw NaN outputs are differential evidence, not an independent oracle. */
    for (unsigned p = 0; p < 112; ++p)
        for (unsigned j = 0; j < sizeof(shifts) / sizeof(*shifts); ++j)
            for (unsigned sign = 0; sign < 2; ++sign) {
                U result = scale(INF | (ONE << p) | ((U)sign << 127), shifts[j]);
                if (emit_result(&result, sizeof(result)) != sizeof(result)) return 8;
            }
    return 0;
}
