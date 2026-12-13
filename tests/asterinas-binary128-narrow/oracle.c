/* SPDX-License-Identifier: MIT OR Apache-2.0 */
#include <stdint.h>

typedef unsigned __int128 U;
extern uint64_t quad_to_double(uint64_t low, uint64_t high);

/* An independent integer quantizer: explicitly scale an exact dyadic value
   into units of the target ULP. Only NaN payload/canonicalization follows a
   target policy; these encodings are not numerical ties. */
static const U implicit = (U)1 << 112;
static const U fmask = ((U)1 << 112) - 1;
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

static uint64_t quantize(U bits) {
    uint64_t sign = (uint64_t)(bits >> 127) << 63;
    unsigned field = (unsigned)(bits >> 112) & 0x7fff;
    U frac = bits & fmask;
    if (field == 0x7fff) {
        uint64_t exp = UINT64_C(0x7ff) << 52;
        if (!frac)
            return sign | exp;
        return sign | exp | (UINT64_C(1) << 51)
            | ((uint64_t)(frac >> 60) & ((UINT64_C(1) << 51) - 1));
    }
    if (!field && !frac)
        return sign;

    U significand = field ? implicit | frac : frac;
    int scale = (field ? (int)field - 16383 : -16382) - 112;
    int exponent = (int)top_bit(significand) + scale;
    if (exponent < -1022)
        return sign | (uint64_t)round_right(significand, (unsigned)(-1074 - scale));
    if (exponent > 1023)
        return sign | (UINT64_C(0x7ff) << 52);

    unsigned shift = (unsigned)((exponent - 52) - scale);
    U mantissa = round_right(significand, shift);
    if (mantissa == ((U)1 << 53)) {
        ++exponent; /* may carry out to infinity, with fraction zero */
        mantissa >>= 1;
    }
    return sign | ((uint64_t)(exponent + 1023) << 52)
        | ((uint64_t)mantissa & ((UINT64_C(1) << 52) - 1));
}

static int check(U input) {
    ++count;
    return quad_to_double((uint64_t)input, (uint64_t)(input >> 64)) == quantize(input);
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
    const U half_ulp = (U)1 << 59;
    const uint64_t normal_bits[3] = {0, 1, (UINT64_C(1) << 52) - 1};

    if (!pair(0) || !pair(1) || !window(implicit) || !window(infin) ||
        !pair(infin | 1) || !pair(infin | half_ulp) ||
        !pair(infin | ((U)1 << 111)) || !pair(infin | fmask))
        return 12;
    /* Every target normal exponent with both tie parities and carry ties.
       At exponent 1023 the final window straddles the infinity threshold. */
    for (int e = -1022; e <= 1023; ++e)
        for (unsigned i = 0; i < 3; ++i) {
            U q = ((U)(e + 16383) << 112) | ((U)normal_bits[i] << 60) | half_ulp;
            if (!window(q))
                return 13;
        }
    /* Underflow midpoint and every target subnormal mantissa width,
       alternating parity and minimum-normal promotion. */
    if (!window(encode(1, -1075)))
        return 14;
    for (unsigned i = 0; i < 52; ++i) {
        uint64_t m = UINT64_C(1) << i;
        if (!window(encode(2 * m + 1, -1075)) ||
            !window(encode(2 * m + 3, -1075)))
            return 14;
    }
    if (!window(encode((UINT64_C(1) << 53) - 1, -1075)))
        return 14;
    /* Every quad exponent field, then targeted and arbitrary random
       significands. The targeted exponent interval includes both limits. */
    for (unsigned e = 0; e <= 0x7fff; ++e) {
        uint64_t hi = rng(), lo = rng();
        if (!pair(((U)e << 112) | ((((U)hi << 64) | lo) & fmask)))
            return 15;
    }
    for (unsigned i = 0; i < 65536; ++i) {
        uint64_t hi = rng(), lo = rng(), e = rng() % 2200 + (16383 - 1100);
        U raw = ((U)hi << 64) | lo;
        if (!check(raw) || !pair(((U)e << 112) | (raw & fmask)))
            return 16;
    }
    return count == 299632 ? 0 : 17;
}
