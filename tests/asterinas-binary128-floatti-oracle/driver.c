/* x86-64-none scalar soft-float wire: machine word pair in/out, no host quad. */
#include <stdint.h>
typedef unsigned __int128 wire;
extern wire __floattitf(__int128);
extern wire __floatuntitf(wire);
static const wire sign = (wire)1 << 127;
static const wire fraction = ((wire)1 << 112) - 1;

static wire encode(wire x) {
    if (!x) return 0;
    /* Independent highest set bit by shift-by-one, not the source's CLZ path. */
    unsigned msb = 0;
    for (wire y = x; y > 1; y >>= 1) ++msb;
    unsigned exponent = 16383 + msb;
    wire sig;
    if (msb <= 112) {
        sig = x << (112 - msb);
    } else {
        const unsigned lost = msb - 112;
        sig = x >> lost;
        const wire residue = x - (sig << lost);
        const wire halfway = (wire)1 << (lost-1);
        if (residue > halfway || (residue == halfway && (sig & 1))) ++sig;
        if (sig == ((wire)1 << 113)) { sig >>= 1; ++exponent; }
    }
    return ((wire)exponent << 112) | (sig & fraction);
}

static int check(wire x) {
    wire want_u = encode(x);
    const int negative = (x & sign) != 0;
    const wire want_i = negative ? encode((wire)0 - x) | sign : want_u;
#ifdef INJECT_TIE_ERROR
    /* 2^113+1 is exactly midway and must round to the even lower result. */
    if (x == (((wire)1 << 113) + 1)) ++want_u;
#endif
    if (__floatuntitf(x) != want_u) return 11;
    if (__floattitf((__int128)x) != want_i) return 12;
    return 0;
}

static uint64_t next(uint64_t *state) {
    uint64_t x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    return *state = x;
}

int run_vectors(void) {
    const wire edge[] = {0, 1, 2, 3, 42, ~(wire)0, ~(wire)1, sign, sign+1, sign-1,
                        (wire)1 << 64, ((wire)1 << 64) - 1};
    for (unsigned i = 0; i < sizeof(edge)/sizeof(edge[0]); ++i) {
        const int r = check(edge[i]);
        if (r) return r;
    }
    for (unsigned i = 1; i < 128; ++i) {
        const wire v = (wire)1 << i;
        const int r = check(v-1) | check(v) | check(v+1)
                    | check(1-v) | check(0-v) | check(~v);
        if (r) return r;
    }
    /* Exhaust low residues at all 15 inexact exponents, with even/odd
       retained tails and both exponent-carry and non-carry values. */
    for (unsigned e = 113; e < 128; ++e) {
        const unsigned step = 1U << (e - 112);
        const wire base = (wire)1 << e;
        const wire end = base | (base-1);
        for (unsigned r = 0; r < step; ++r) {
            const wire a = base+r, b = a+step, c = end-r;
            const int rc = check(a) | check(b) | check(c)
                         | check(0-a) | check(0-b) | check(0-c);
            if (rc) return rc;
        }
    }
    uint64_t state = UINT64_C(0x9f13d23ca8c639d1);
    for (unsigned i = 0; i < 65536; ++i) {
        const uint64_t hi = next(&state), lo = next(&state);
        const wire x = (wire)hi << 64 | lo;
        const unsigned e = next(&state) & 127;
        const int rc = check(x) | check(0-x) | check(x >> e) | check(0-(x >> e));
        if (rc) return rc;
    }
    return 0;
}
