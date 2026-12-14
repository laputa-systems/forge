/* SPDX-License-Identifier: MIT OR Apache-2.0 */
#include <stdint.h>
typedef __uint128_t U;
typedef uint16_t H;
#define S127 ((U)1 << 127)
#define QF (((U)1 << 112) - 1)
#define QEXP ((U)32767 << 112)
#define HID ((H)0x7c00)
#if HALF_QUAD_CASE == 1
extern U call(H);
#else
extern H call(U);
#endif
static unsigned high_bit(uint64_t n) {
    unsigned p = 0;
    while (n >>= 1) ++p;
    return p;
}
static U integer_quads(uint64_t units, int bias) {
    if (units == 0) return 0;
    unsigned leading = high_bit(units);
    return ((U)(16383 + (int)leading + bias) << 112)
        | ((((U)units) << (112 - leading)) & QF);
}
#if HALF_QUAD_CASE == 1
static U expect_widen(H h) {
    unsigned exp = (h >> 10) & 31, f = h & 1023;
    U sign = (h & 0x8000) ? S127 : 0, magnitude;
    if (exp == 31) magnitude = QEXP | ((U)f << 102);
    else if (!exp) magnitude = integer_quads(f, -24);
    else magnitude = integer_quads(1024 + f, (int)exp - 25);
    return sign | magnitude;
}
int test_main(void) {
    for (unsigned h = 0; h <= 65535U; ++h) {
        U exp = expect_widen((H)h);
#ifdef WRONG_NAN
        if ((h & 0x7fff) == 0x7c01) exp ^= (U)1 << 102;
#endif
        if (call((H)h) != exp) return 11;
    }
    return 0;
}
#else
static U round_shift(U x, unsigned shift) {
    U q = x >> shift, r = x - (q << shift), midpoint = (U)1 << (shift - 1);
    return q + (r > midpoint || (r == midpoint && (q & 1U)));
}
static H expect_narrow(U q) {
    H sign = q & S127 ? 0x8000 : 0;
    unsigned exp = (unsigned)((q >> 112) & 32767);
    U f = q & QF;
    if (exp == 32767) return sign | HID | (f ? 0x200 | (H)((f >> 102) & 511) : 0);
    int e = (int)exp - 16383;
    if (e < -25) return sign;
    if (e > 15) return sign | HID;
    U sig = ((U)1 << 112) | f;
    if (e < -14) return sign | (H)round_shift(sig, (unsigned)(88 - e));
    return sign | (H)(((e + 14) << 10) + round_shift(sig, 102));
}
/* Positive half values are integral multiples of 2^-24. At HID use the
 * virtual upper finite value for the overflow rounding boundary. */
static uint64_t half_units(unsigned h) {
    unsigned e = h >> 10, f = h & 1023;
    return e ? (uint64_t)(1024 + f) << (e - 1) : f;
}
static int match(U q) {
    H exp = expect_narrow(q);
#ifdef WRONG_TIE
    if (q == integer_quads(1, -25)) exp ^= 1;
#endif
    return call(q) == exp;
}
static uint64_t next(uint64_t *s) {
    *s ^= *s << 13; *s ^= *s >> 7; *s ^= *s << 17;
    return *s;
}
int test_main(void) {
    for (unsigned h = 0; h < HID; ++h) {
        U midpoint = integer_quads(half_units(h) + half_units(h + 1), -25);
        U exact = integer_quads(half_units(h), -24);
        for (unsigned sign = 0; sign < 2; ++sign) {
            U s = sign ? S127 : 0;
            if (!match(s | exact)) return 12;
            for (int i = -2; i <= 2; ++i)
                if (!match(s | (midpoint + (U)i))) return 13;
        }
    }
    for (unsigned p = 0; p < 1024; ++p) {
        U payload = ((U)p << 102);
        for (unsigned sticky = 0; sticky < 2; ++sticky)
            for (unsigned sign = 0; sign < 2; ++sign)
                if (!match((sign ? S127 : 0) | QEXP | payload | sticky)) return 14;
    }
    uint64_t state = UINT64_C(0x23f7021a3823bb89);
    for (unsigned i = 0; i < 100000; ++i) {
        uint64_t hi = next(&state), lo = next(&state);
        U q = ((U)hi << 64) | lo;
        if (!match(q)) return 15;
        unsigned edge_exp = 16383 - 27 + (i % 46);
        if (!match((q & (S127 | QF)) | ((U)edge_exp << 112))) return 16;
    }
    return 0;
}
#endif
