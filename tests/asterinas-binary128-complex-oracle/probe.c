// SPDX-License-Identifier: MIT OR Apache-2.0
#include <stdint.h>
typedef __uint128_t U;
typedef struct { U re, im; } QuadPair;
extern void *call_complex(QuadPair *, const U *);
extern long emit_result(const void *, unsigned long);

#define ONE ((U)1)
#define SIGN (ONE << 127)
#define HIDDEN (ONE << 112)
#define FRAC (HIDDEN - 1)
#define INF ((U)0x7fff << 112)
#define QNAN (INF | (ONE << 111))

static uint64_t rng = UINT64_C(0x498de72d019ba619);
static uint64_t digest = UINT64_C(14695981039346656037);
static unsigned exact_count, special_count, differential_count;

static uint64_t next(void) {
    rng ^= rng >> 12; rng ^= rng << 25; rng ^= rng >> 27;
    return rng * UINT64_C(2685821657736338717);
}

// Round a small exact rational once, without floating point or any wide
// division helpers. The fixture keeps the final exponent normal; the
// explicit tiny cases below separately exercise the subnormal ABI.
static U ratio(int n, int den, int scale) {
    if (!n) return 0;
    U sign = n < 0 ? SIGN : 0;
    uint64_t x = n < 0 ? (uint64_t)-n : (uint64_t)n;
    uint64_t d = (uint64_t)den;
    int e = scale;
    while (x >= 2*d) { d <<= 1; ++e; }
    while (x < d) { x <<= 1; --e; }
    x -= d;
    U bits = HIDDEN;
    for (unsigned i = 112; i; --i) {
        x <<= 1;
        if (x >= d) {
            bits |= ONE << (i-1);
            x -= d;
        }
    }
    if (2*x > d || (2*x == d && (bits & 1))) ++bits;
    if (bits == 2*HIDDEN) { bits >>= 1; ++e; }
    return sign | ((U)(e+16383) << 112) | (bits & FRAC);
}
static int value_equal(U actual, U want) {
    if (want == QNAN) return (actual & ~SIGN) > INF && (actual & (ONE << 111));
    return actual == want;
}
static int one(U a, U b, U c, U d, U re, U im, int check) {
    struct { U before; QuadPair value; U after; } out = {
        SIGN | UINT64_C(0xde86c27985dc76f1), {~(U)0, ~(U)0}, HIDDEN | UINT64_C(0x56dcdf251c488a4f)
    };
    U args[4] = {a,b,c,d};
    void *result = call_complex(&out.value, args);
    if (result != &out.value) return 30;
    if (out.before != (SIGN | UINT64_C(0xde86c27985dc76f1)) ||
        out.after != (HIDDEN | UINT64_C(0x56dcdf251c488a4f))) return 31;
    for (unsigned i = 0; i < 4; ++i) {
        const U want[] = {a,b,c,d};
        if (args[i] != want[i]) return 32;
    }
#ifdef SWAP_EXPECTED_RESULT
    U t = re; re = im; im = t;
#endif
    if (check && !value_equal(out.value.re, re)) return 33;
    if (check && !value_equal(out.value.im, im)) return 34;
    const U actual[] = {out.value.re, out.value.im};
    for (unsigned i = 0; i < 2; ++i) {
        digest = (digest ^ (uint64_t)actual[i]) * UINT64_C(1099511628211);
        digest = (digest ^ (uint64_t)(actual[i] >> 64)) * UINT64_C(1099511628211);
    }
    return 0;
}
static int rational(int a,int b,int c,int d,int nscale,int dscale) {
    int den = c*c+d*d;
    return one(ratio(a,1,nscale),ratio(b,1,nscale),ratio(c,1,dscale),ratio(d,1,dscale),
               ratio(a*c+b*d,den,nscale-dscale),ratio(b*c-a*d,den,nscale-dscale),1);
}
int fixture(void) {
#define TEST(expr) do { int rc = (expr); if (rc) return rc; } while (0)
    const int scales[] = {-8011,-4096,-17,-1,0,1,17,4096,8009};
    for (int a=-5; a<=5; ++a) if (a)
        for (int b=-5; b<=5; ++b) if (b)
            for (int c=-5; c<=5; ++c) if (c)
                for (int d=-5; d<=5; ++d) if (d) {
                    TEST(rational(a,b,c,d,0,0)); ++exact_count;
                }
    for (unsigned i=0; i<48000; ++i) {
        int vals[4];
        for (unsigned j=0; j<4; ++j) {
            int v = (int)(next() & 63) - 32;
            vals[j] = v == 0 ? 1 : v;
        }
        unsigned ns = (unsigned)((next() >> 12) % 9), ds = (unsigned)((next() >> 12) % 9);
        TEST(rational(vals[0],vals[1],vals[2],vals[3],scales[ns],scales[ds]));
        ++exact_count;
    }
    U rone = ratio(1,1,0), two = ratio(1,1,1), three = ratio(3,1,0);
    TEST(one(1,SIGN|1,rone,0,1,SIGN|1,1)); ++special_count;
    TEST(one(HIDDEN,SIGN|HIDDEN,two,0,HIDDEN>>1,SIGN|(HIDDEN>>1),1)); ++special_count;
    TEST(one(rone,two,0,0,INF,INF,1)); ++special_count;
    TEST(one(rone,SIGN|two,SIGN,0,SIGN|INF,INF,1)); ++special_count;
    TEST(one(INF,0,rone,rone,INF,SIGN|INF,1)); ++special_count;
    TEST(one(rone,two,INF,0,0,0,1)); ++special_count;
    TEST(one(QNAN,QNAN,rone,three,QNAN,QNAN,1)); ++special_count;
    const U edge[] = {0,SIGN,1,SIGN|1,FRAC,HIDDEN,HIDDEN|1,rone,rone|1,SIGN|rone,
        INF-1,SIGN|(INF-1),INF,SIGN|INF,INF|1,QNAN|7,SIGN|QNAN|33};
    for (unsigned i=0; i<16000; ++i) {
        U vals[4];
        for (unsigned j=0; j<4; ++j) {
            uint64_t p = next(), q = next();
            vals[j] = ((p & 3) == 0) ? (((U)p<<64) | q)
                                    : edge[(unsigned)((q >> 8) % (sizeof(edge)/sizeof(*edge)))];
        }
        // Exact byte-for-byte regression coverage once compared against
        // the separate stock-revision result receipt. Not an independent oracle.
        TEST(one(vals[0],vals[1],vals[2],vals[3],0,0,0)); ++differential_count;
    }
    const uint64_t receipt[] = {exact_count,special_count,differential_count,digest};
    return emit_result(receipt, sizeof(receipt)) == sizeof(receipt) ? 0 : 35;
}
