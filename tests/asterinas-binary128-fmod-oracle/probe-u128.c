// SPDX-License-Identifier: MIT OR Apache-2.0
#include <stdint.h>
typedef __uint128_t U;
extern U __udivti3(U, U), __umodti3(U, U);

static uint64_t rng = UINT64_C(0x87f7259e72e0edb1);
static uint64_t next(void) {
    rng ^= rng >> 12;
    rng ^= rng << 25;
    rng ^= rng >> 27;
    return rng * UINT64_C(2685821657736338717);
}
static int one(U n, U d) {
    if (!d) return 46;  // The original provider requires a nonzero divisor.
    U q = 0, r = 0;
    for (unsigned i = 128; i != 0; --i) {
        int carry = (int)(r >> 127);
        r = (r << 1) | ((n >> (i - 1)) & 1);
        q <<= 1;
        if (carry || r >= d) { r -= d; q |= 1; }
    }
#ifdef WRONG_QUOTIENT
    q ^= 1;
#endif
    if (__udivti3(n, d) != q) return 47;
    if (__umodti3(n, d) != r) return 48;
    return 0;
}
int fixture(void) {
    #define CASE(n,d) do { int rc = one((n),(d)); if (rc) return rc; } while (0)
    U max = ~(U)0, mid = (U)1 << 64, top = (U)1 << 127;
    const U exact[] = {0,1,2,3,mid-1,mid,mid+1,top-1,top,top+1,max-1,max};
    for (unsigned a = 0; a < sizeof(exact)/sizeof(*exact); ++a)
        for (unsigned b = 1; b < sizeof(exact)/sizeof(*exact); ++b)
            CASE(exact[a], exact[b]);
    for (unsigned bit = 1; bit < 128; ++bit) {
        U d = (U)1 << bit;
        CASE(max,d-1); CASE(max,d); CASE(max,d+1); CASE(d-1,d); CASE(d+1,d);
    }
    for (unsigned i = 0; i < 60000; ++i) {
        U n = (U)next() << 64;
        n |= next();
        U d = (U)next() << 64;
        d |= next();
        d >>= (i % 128);
        CASE(n,d | 1);
    }
    return 0;
}
