/* One pinned x86-64-none C ABI in both directions, without C quad. */
#include <stdint.h>
typedef unsigned __int128 wire;
extern int32_t __fixtfsi(wire);
extern uint32_t __fixunstfsi(wire);
extern wire __floatsitf(int32_t);
extern wire __floatunsitf(uint32_t);

static const wire sign = (wire)1 << 127;
static const wire inf = (wire)0x7fff << 112;
static const wire fraction = ((wire)1 << 112)-1;

static wire encode(uint32_t x) {
    if (!x) return 0;
    unsigned e = 0;
    for (uint32_t y = x; y > 1; y >>= 1) ++e;
    return ((wire)(e+16383) << 112) | (((wire)x << (112-e)) & fraction);
}
static int check_integer(uint32_t x) {
    const wire expect_u = encode(x);
    const wire expect_s = x >> 31 ? encode(UINT32_C(0)-x) | sign : expect_u;
    if (__floatunsitf(x) != expect_u) return 11;
    if (__floatsitf((int32_t)x) != expect_s) return 12;
    return 0;
}

static int check_quad(wire x) {
    const unsigned exp = (x >> 112) & 0x7fff;
    const unsigned neg = (x & sign) != 0;
    const wire sig = x & fraction;
    const uint32_t top = UINT32_C(1) << 31;
    uint32_t want_u = 0, want_s = 0;
    if (exp >= 16383 && !(exp == 0x7fff && sig)) {
        const unsigned scale = exp - 16383;
        if (scale > 31) {
            want_u = neg ? 0 : UINT32_MAX;
            want_s = neg ? top : INT32_MAX;
        } else {
            const uint32_t n = (uint32_t)((sig | (wire)1 << 112) >> (112-scale));
            want_u = neg ? 0 : n;
            want_s = n >= top ? (neg ? top : INT32_MAX) : (neg ? UINT32_C(0)-n : n);
        }
    }
#ifdef INJECT_NAN_ERROR
    if (x == (inf | 1)) want_u = UINT32_MAX; /* positive signaling NaN must yield zero */
#endif
    if ((uint32_t)__fixtfsi(x) != want_s) return 13;
    if (__fixunstfsi(x) != want_u) return 14;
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
    const uint32_t edge[] = {0,1,2,3,INT32_MAX,UINT32_C(1)<<31,(UINT32_C(1)<<31)+1,UINT32_MAX,UINT32_MAX-1};
    for (unsigned i = 0; i < sizeof(edge)/sizeof(edge[0]); ++i) {
        const int r = check_integer(edge[i]); if (r) return r;
    }
    for (unsigned i = 1; i < 32; ++i) {
        const uint32_t v = UINT32_C(1) << i;
        const int r = check_integer(v-1) | check_integer(v) | check_integer(v+1)
                    | check_integer(1-v) | check_integer(0-v) | check_integer(~v);
        if (r) return r;
    }
    for (unsigned e = 1; e < 0x8000; ++e) {
        const wire v = (wire)e << 112;
        for (unsigned neg = 0; neg < 2; ++neg) {
            const wire s = neg ? sign : 0;
            const int r = check_quad(s | (v-1)) | check_quad(s | v)
                        | check_quad(s | (v+1)) | check_quad(s | (v|fraction));
            if (r) return r;
        }
    }
    for (unsigned e = 31; e <= 32; ++e) {
        const wire c = (wire)(16383 + e) << 112;
        const wire a = (wire)1 << (112 - e);
        const wire v[] = { c - a*2 - 1, c - a*2, c - a*2 + 1, c, c+a-1,c+a,c+a+1 };
        for (unsigned i = 0; i < sizeof(v)/sizeof(v[0]); ++i) {
            const int r = check_quad(v[i]) | check_quad(sign | v[i]); if (r) return r;
        }
    }
    for (unsigned neg = 0; neg < 2; ++neg) {
        const wire s = neg ? sign : 0;
        const int r = check_quad(s); if (r) return r;
        for (unsigned b = 0; b < 112; ++b) {
            const int n = check_quad(s | inf | (wire)1 << b); if (n) return n;
        }
    }
    uint64_t state = UINT64_C(0x61c8864680b583eb);
    for (unsigned i = 0; i < 65536; ++i) {
        const uint64_t hi = next(&state), lo = next(&state);
        const unsigned e = hi & 31;
        const wire x = (wire)hi << 64 | lo;
        const wire s = x & sign;
        const wire center = (wire)(16383 + e) << 112
            | (wire)(lo & ((UINT64_C(1)<<e)-1)) << (112-e);
        const int r = check_integer((uint32_t)lo)
            | check_quad(x) | check_quad(s | (center-1))
            | check_quad(s | center) | check_quad(s | (center+1));
        if (r) return r;
    }
    return 0;
}
