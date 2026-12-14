/* SPDX-License-Identifier: MIT OR Apache-2.0 */
#include <stdint.h>

typedef unsigned __int128 bits;
#ifndef ILOGB_ONLY
extern bits original_abs(bits) __asm__(ORIGINAL_ABS);
extern bits original_copysign(bits, bits) __asm__(ORIGINAL_COPYSIGN);
#ifndef SIGN_ONLY
extern _Bool original_finite(bits) __asm__(ORIGINAL_FINITE);
extern bits original_fmax(bits, bits) __asm__(ORIGINAL_FMAX);
extern long emit_result(const void *, unsigned long);
#endif
#endif
#if !defined(SIGN_ONLY) && !defined(SKIP_ILOGB)
extern int32_t original_ilogb(bits) __asm__(ORIGINAL_ILOGB);
#endif

#define SIGN ((bits)1 << 127)
#define ONE ((bits)0x3fff << 112)
#define INF ((bits)0x7fff << 112)
#define FRAC (((bits)1 << 112) - 1)
#if !defined(SIGN_ONLY) && !defined(ILOGB_ONLY)
static int nan(bits x) { return (x & ~SIGN) > INF; }

static bits order_key(bits x) {
    return x & SIGN ? ~x : x ^ SIGN;
}
#endif

#if !defined(SIGN_ONLY) && !defined(SKIP_ILOGB)
static int32_t exponent_oracle(bits x) {
    x &= ~SIGN;
    if (!x || x > INF) return INT32_MIN;
    if (x == INF) return INT32_MAX;
    if (x >= (bits)1 << 112) return (int32_t)(x >> 112) - 16383;
    /* A subnormal is the unsigned significand times 2^-16494. */
    unsigned rank = 0;
    while (x >>= 1) ++rank;
    return (int32_t)rank - 16494;
}
#endif

static int check(bits x, bits y) {
#ifdef ILOGB_ONLY
    (void)y;
    int32_t want = exponent_oracle(x);
#ifdef WRONG_EXPONENT
    want ^= 1;
#endif
    return original_ilogb(x) != want ? 10 : 0;
#else
    bits want = x & ~SIGN;
#ifdef WRONG_SIGN
    want ^= SIGN;
#endif
    if (original_abs(x) != want) return 7;
    if (original_copysign(x, y) != ((x & ~SIGN) | (y & SIGN))) return 8;
#ifndef SIGN_ONLY
    int finite = (x & INF) != INF;
#ifdef WRONG_FINITE
    finite = !finite;
#endif
    if (original_finite(x) != finite) return 9;
#ifndef SKIP_ILOGB
    if (original_ilogb(x) != exponent_oracle(x)) return 10;
#endif
    bits got = original_fmax(x, y);
    if (nan(x) && nan(y)) {
        /* Do not assert a nonstandard payload or quieting preference. */
        if (!nan(got) || emit_result(&got, sizeof got) != sizeof got) return 11;
    } else {
        bits max = nan(x) ? y : nan(y) ? x
            : ((x | y) == SIGN ? x : order_key(x) < order_key(y) ? y : x);
        if (got != max) return 12;
    }
#endif
    return 0;
#endif
}

#define CHECK(x, y) do { int r = check(x, y); if (r) return r; } while (0)
static uint64_t next(uint64_t *s) {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    return *s;
}

int fixture(void) {
    const bits edge[] = { 0, SIGN, 1, SIGN | 1, FRAC, SIGN | FRAC,
        (bits)1 << 112, SIGN | ((bits)1 << 112), ONE, SIGN | ONE,
        INF - 1, SIGN | (INF - 1), INF, SIGN | INF,
        INF | 1, SIGN | INF | 1, INF | ((bits)1 << 111),
        SIGN | INF | FRAC };
    for (unsigned i = 0; i < sizeof edge / sizeof *edge; ++i)
        for (unsigned j = 0; j < sizeof edge / sizeof *edge; ++j)
            CHECK(edge[i], edge[j]);

    for (unsigned field = 0; field <= 0x7fff; ++field) {
        bits x = (bits)field << 112;
        CHECK(x, x | 1);
        CHECK(x | SIGN | FRAC, (x | SIGN) ^ 1);
    }
    for (unsigned i = 0; i < 112; ++i) {
        bits bit = (bits)1 << i;
        CHECK(bit, SIGN | bit);
        CHECK(SIGN | bit, bit - 1);
        CHECK(INF | bit, SIGN | ONE);
        CHECK(SIGN | INF | bit, INF | (bit ^ FRAC));
    }

    uint64_t seed = UINT64_C(0xdc179f42b5037a2f);
    for (unsigned i = 0; i < 65536; ++i) {
        bits x = (bits)next(&seed) << 64;
        x |= next(&seed);
        bits y = (bits)next(&seed) << 64;
        y |= next(&seed);
        CHECK(x, y);
        CHECK(y, x);
    }
    return 0;
}
