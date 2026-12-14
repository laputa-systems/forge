// SPDX-License-Identifier: MIT OR Apache-2.0
#include <stdint.h>
typedef __uint128_t U;
typedef struct { U re, im; } QuadPair;
extern void *call_complex(QuadPair *, const U *);

static uint64_t rng = UINT64_C(0x13946a1e3d0cb5b1);
static uint64_t next(void) {
    rng ^= rng >> 12; rng ^= rng << 25; rng ^= rng >> 27;
    return rng * UINT64_C(2685821657736338717);
}
static int one(U re, U im) {
    const U before = ((U)UINT64_C(0x711f247d418cac48) << 64) | UINT64_C(0x48ef991ba11aa0a0);
    const U after = ((U)UINT64_C(0x526f89c202732ace) << 64) | UINT64_C(0xccf012e412ff4425);
    struct { U before; QuadPair value; U after; } box = {before, {~re, ~im}, after};
    U args[2] = {re, im};
    if (call_complex(&box.value, args) != &box.value) return 50;
    if (box.before != before || box.after != after) return 51;
    if (args[0] != re || args[1] != im) return 52;
#ifdef SWAP_EXPECTED_RESULT
    U t=re; re=im; im=t;
#endif
    if (box.value.re != re || box.value.im != im) return 53;
    return 0;
}
int fixture(void) {
    for (unsigned bit=0; bit<128; ++bit) {
        const U v = (U)1 << bit;
        int rc = one(v, ~v);
        if (rc) return rc;
        rc = one(~v, v);
        if (rc) return rc;
    }
    for (unsigned i=0; i<65536; ++i) {
        U re=(U)next() << 64, im=(U)next() << 64;
        re |= next(); im |= next();
        int rc=one(re,im);
        if (rc) return rc;
    }
    return 0;
}
