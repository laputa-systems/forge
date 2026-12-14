/* SPDX-License-Identifier: MIT OR Apache-2.0 */
#include <stdint.h>

typedef unsigned __int128 U;
static uint64_t rng_state = UINT64_C(0x18452925ec11abe3);
static unsigned count;
static uint64_t rng(void) {
    uint64_t x = rng_state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    rng_state = x;
    return x;
}

static unsigned top_bit(U v) {
    uint64_t hi = v >> 64;
    if (hi)
        return 127u - (unsigned)__builtin_clzll(hi);
    return 63u - (unsigned)__builtin_clzll((uint64_t)v);
}

#if WIDTH_CASE == 1 || WIDTH_CASE == 2
#if WIDTH_CASE == 1
enum { E = 11, M = 52 };
#else
enum { E = 8, M = 23 };
#endif
extern U call(uint64_t);
static const uint64_t frac_mask = (UINT64_C(1) << M) - 1;
static const unsigned exp_mask = (1u << E) - 1;
static const int bias = (1 << (E - 1)) - 1;

static U extend(uint64_t v) {
    U sign = (U)(v >> (M + E) & 1) << 127;
    unsigned e = v >> M & exp_mask;
    uint64_t f = v & frac_mask;
    if (e == exp_mask) {
#ifdef WRONG_NAN
        if (f)
            f |= UINT64_C(1) << (M - 1);
#endif
        return sign | (U)0x7fff << 112 | (U)f << (112 - M);
    }
    if (!e && !f)
        return sign;

    /* Represent an exact dyadic, use its leading bit as the quad exponent,
       then shift the normalized coefficient into the quad fraction. */
    U sig = f | (e ? UINT64_C(1) << M : 0);
    unsigned leading = top_bit(sig);
    int scale = (e ? (int)e - bias : 1 - bias) - M;
    return sign | (U)(scale + (int)leading + 16383) << 112
        | (sig - ((U)1 << leading)) << (112 - leading);
}

static int check(uint64_t v) {
    ++count;
    return call(v) == extend(v);
}
static int pair(uint64_t v) {
    return check(v) && check(v | (UINT64_C(1) << (M + E)));
}

int test_main(void) {
    const uint64_t quiet = UINT64_C(1) << (M - 1);
    const uint64_t patterns[] = {0, 1, frac_mask, quiet - 1, quiet, quiet + 1};
    for (unsigned e = 0; e <= exp_mask; ++e)
        for (unsigned j = 0; j < sizeof(patterns) / sizeof(patterns[0]); ++j)
            if (!pair((uint64_t)e << M | patterns[j]))
                return 11;
    for (unsigned i = 0; i < M; ++i) {
        uint64_t x = UINT64_C(1) << i;
        if (!pair(x - 1) || !pair(x) || !pair(x + 1))
            return 12;
    }
    for (unsigned i = 0; i < 65536; ++i) {
        uint64_t v = rng();
#if WIDTH_CASE == 2
        v = (uint32_t)v;
#endif
        if (!check(v))
            return 13;
    }
    unsigned expected = WIDTH_CASE == 1 ? 90424 : 68746;
    return count == expected ? 0 : 90;
}
#elif WIDTH_CASE == 3
extern uint32_t call(uint64_t, uint64_t);
static const U implicit = (U)1 << 112;
static const U fmask = ((U)1 << 112) - 1;
static U round_right(U value, unsigned n) {
    if (!n)
        return value;
    if (n >= 128)
        return 0; /* value is at most 113 bits */
    U whole = value >> n;
    U residue = value - (whole << n);
    U half = (U)1 << (n - 1);
#ifdef BACKWARD_TIE
    return whole + (residue > half || (residue == half && !(whole & 1)));
#else
    return whole + (residue > half || (residue == half && (whole & 1)));
#endif
}

static uint32_t quantize(U bits) {
    uint32_t sign = (uint32_t)(bits >> 127) << 31;
    unsigned field = (unsigned)(bits >> 112) & 0x7fff;
    U frac = bits & fmask;
    if (field == 0x7fff) {
        uint32_t exp = UINT32_C(0xff) << 23;
        if (!frac)
            return sign | exp;
        return sign | exp | (UINT64_C(1) << 22)
            | ((uint32_t)(frac >> 89) & ((UINT64_C(1) << 22) - 1));
    }
    if (!field && !frac)
        return sign;

    U significand = field ? implicit | frac : frac;
    int scale = (field ? (int)field - 16383 : -16382) - 112;
    int exponent = (int)top_bit(significand) + scale;
    if (exponent < -126)
        return sign | (uint32_t)round_right(significand, (unsigned)(-149 - scale));
    if (exponent > 127)
        return sign | (UINT32_C(0xff) << 23);

    unsigned shift = (unsigned)((exponent - 23) - scale);
    U mantissa = round_right(significand, shift);
    if (mantissa == ((U)1 << 24)) {
        ++exponent; /* may carry out to infinity, with fraction zero */
        mantissa >>= 1;
    }
    return sign | ((uint32_t)(exponent + 127) << 23)
        | ((uint32_t)mantissa & ((UINT64_C(1) << 23) - 1));
}

static int check(U input) {
    ++count;
    return call((uint64_t)input, (uint64_t)(input >> 64)) == quantize(input);
}

static int pair(U value) {
    return check(value) && check(value | ((U)1 << 127));
}

/* Signed windows include the preceding and following representable quads. */
static int window(U midpoint) {
    return pair(midpoint - 1) && pair(midpoint) && pair(midpoint + 1);
}

/* Encode positive exact n * 2^power, used only where a normal quad fits. */
static U encode(uint64_t n, int power) {
    unsigned i = top_bit(n);
    return ((U)(power + (int)i + 16383) << 112) | (((U)n << (112 - i)) & fmask);
}

int test_main(void) {
    const U infin = (U)0x7fff << 112;
    const U half_ulp = (U)1 << 88;
    const uint32_t normal_bits[3] = {0, 1, (UINT64_C(1) << 23) - 1};

    if (!pair(0) || !pair(1) || !window(implicit) || !window(infin) ||
        !pair(infin | 1) || !pair(infin | half_ulp) ||
        !pair(infin | ((U)1 << 111)) || !pair(infin | fmask))
        return 12;
    /* Every target normal exponent with both tie parities and carry ties.
       At exponent 127 the final window straddles the infinity threshold. */
    for (int e = -126; e <= 127; ++e)
        for (unsigned i = 0; i < 3; ++i) {
            U q = ((U)(e + 16383) << 112) | ((U)normal_bits[i] << 89) | half_ulp;
            if (!window(q))
                return 13;
        }
    /* Underflow midpoint and every target subnormal mantissa width,
       alternating parity and minimum-normal promotion. */
    if (!window(encode(1, -150)))
        return 14;
    for (unsigned i = 0; i < 23; ++i) {
        uint64_t m = UINT64_C(1) << i;
        if (!window(encode(2 * m + 1, -150)) ||
            !window(encode(2 * m + 3, -150)))
            return 14;
    }
    if (!window(encode((UINT64_C(1) << 24) - 1, -150)))
        return 14;
    /* Every quad exponent field, then targeted and arbitrary random
       significands. The targeted exponent interval includes both limits. */
    for (unsigned e = 0; e <= 0x7fff; ++e) {
        uint64_t hi = rng(), lo = rng();
        if (!pair(((U)e << 112) | ((((U)hi << 64) | lo) & fmask)))
            return 15;
    }
    for (unsigned i = 0; i < 65536; ++i) {
        uint64_t hi = rng(), lo = rng(), e = rng() % 330 + (16383 - 180);
        U raw = ((U)hi << 64) | lo;
        if (!check(raw) || !pair(((U)e << 112) | (raw & fmask)))
            return 16;
    }
    return count == 267028 ? 0 : 17;
}
#else
#error unsupported width case
#endif
