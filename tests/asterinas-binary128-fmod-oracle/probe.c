// SPDX-License-Identifier: MIT OR Apache-2.0
#include <stdint.h>

typedef __uint128_t U;
typedef struct { uint64_t lo, hi; } Pair;
extern void call_fmod(Pair *, uint64_t, uint64_t, uint64_t, uint64_t);
extern long emit_result(const void *, unsigned long);

#define ONE ((U)1)
#define SIGN (ONE << 127)
#define HIDDEN (ONE << 112)
#define FRACTION (HIDDEN - 1)
#define INF ((U)0x7fff << 112)
#define QUIET (ONE << 111)

static uint64_t rng = UINT64_C(0x8fbfc4bd26d45afa);
static unsigned checks, nan_cases, nonfinite_divisor, exact_zero, underflow, close_gap, far_gap;
static uint64_t digest = UINT64_C(14695981039346656037);

static uint64_t next(void) {
    rng ^= rng >> 12;
    rng ^= rng << 25;
    rng ^= rng >> 27;
    return rng * UINT64_C(2685821657736338717);
}
static U decode(U mag, unsigned *e) {
    *e = (unsigned)(mag >> 112);
    if (*e == 0) {
        *e = 1;  // Subnormals share the minimum normal exponent.
        return mag;
    }
    return HIDDEN | (mag & FRACTION);
}
static U ordinary(U x, U y) {
    U a = x & ~SIGN, b = y & ~SIGN, sign = x & SIGN;
    if (b == INF) ++nonfinite_divisor;
    if (a < b) return x;
    unsigned ae, be;
    U n = decode(a, &ae), d = decode(b, &be), r = 0;
    unsigned distance = ae - be;
    if (distance <= 24) ++close_gap;
    if (distance >= 512) ++far_gap;
    // Long division over an exact integer bit stream. Every step starts
    // with 0 <= r < d; it never overflows 114 bits. No FP, u256, or division
    // helper shared with libm's fast and linear reduction routes.
    for (unsigned i = 113; i != 0; --i) {
        r = (r << 1) | ((n >> (i - 1)) & 1);
        if (r >= d) r -= d;
    }
    while (distance-- && r != 0) {
        r <<= 1;
        if (r >= d) r -= d;
    }
    if (r == 0) {
        ++exact_zero;
        return sign;
    }
    while (be > 1 && r < HIDDEN) {
        --be;
        r <<= 1;
    }
    if (be == 1 && r < HIDDEN) {
        ++underflow;
        return sign | r;
    }
    return sign | ((U)be << 112) | (r & FRACTION);
}

static int one(U x, U y) {
    struct { uint64_t guard_a; Pair value; uint64_t guard_b; } out = {
        UINT64_C(0xabc3612590ef7612), {UINT64_MAX, UINT64_MAX}, UINT64_C(0x76124bc3801dce12)
    };
    U a = x & ~SIGN, b = y & ~SIGN;
    call_fmod(&out.value, x, x >> 64, y, y >> 64);
    if (out.guard_a != UINT64_C(0xabc3612590ef7612) || out.guard_b != UINT64_C(0x76124bc3801dce12)) return 31;
    U got = ((U)out.value.hi << 64) | out.value.lo;
    if (a >= INF || b > INF || b == 0) {
        ++nan_cases;
        if ((got & ~SIGN) <= INF || !(got & QUIET)) return 32;
    } else {
        U want = ordinary(x, y);
#ifdef WRONG_ZERO_SIGN
        if (want == SIGN) want = 0;
#endif
        if (got != want) return 33;
    }
    ++checks;
    digest = (digest ^ out.value.lo) * UINT64_C(1099511628211);
    digest = (digest ^ out.value.hi) * UINT64_C(1099511628211);
    return 0;
}

int fixture(void) {
    const U endpoints[] = {0, 1, 2, FRACTION - 1, FRACTION, HIDDEN, HIDDEN + 1,
        2 * HIDDEN - 1, ((U)16383 << 112), ((U)16384 << 112), ((U)16384 << 112) + 1,
        INF - 1, INF, INF + 1, INF | QUIET, INF | FRACTION};
    #define CASE(a,b) do { int rc = one((a),(b)); if (rc) return rc; } while (0)
    for (unsigned i = 0; i < sizeof(endpoints)/sizeof(*endpoints); ++i)
        for (unsigned j = 0; j < sizeof(endpoints)/sizeof(*endpoints); ++j)
            for (unsigned signs = 0; signs < 4; ++signs)
                CASE(endpoints[i] | ((signs & 1) ? SIGN : 0),
                     endpoints[j] | ((signs & 2) ? SIGN : 0));
    for (unsigned e = 1; e < 0x7fff; ++e) {
        U x = ((U)e << 112) | 7;
        U y = ((U)(e > 14 ? e - 14 : 1) << 112) | 3;
        CASE(x, y);
        CASE(x | SIGN, y | SIGN);
    }
    for (unsigned i = 0; i < 16000; ++i) {
        uint64_t a = next(), b = next(), c = next(), d = next();
        U x = ((U)a << 64) | b;
        U y = ((U)c << 64) | d;
        if (i % 4 == 0) y = (y & (SIGN | FRACTION)) | ((x & ~SIGN) & INF);
        if (i % 4 == 1) y = (y & FRACTION) | 1;
        CASE(x, y);
    }
    if (!nan_cases || !nonfinite_divisor || !exact_zero || !underflow || !close_gap || !far_gap) return 34;
    const uint64_t receipt[] = {checks, nan_cases, nonfinite_divisor, exact_zero, underflow, close_gap, far_gap, digest};
    return emit_result(receipt, sizeof(receipt)) == sizeof(receipt) ? 0 : 35;
}
