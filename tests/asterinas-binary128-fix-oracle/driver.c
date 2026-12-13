/* Raw SysV integer limbs; no C quad arithmetic, host casts, or libc. */
#include <stdint.h>
typedef unsigned __int128 wire;
typedef struct { uint64_t hi, lo; } bits;
extern int64_t __fixtfdi(wire);
extern uint64_t __fixunstfdi(wire);
static const uint64_t sign = UINT64_C(0x8000000000000000);
static const uint64_t fraction = UINT64_C(0x0000ffffffffffff);

static int check(bits x) {
    const wire raw = (wire)x.hi << 64 | x.lo;
    const unsigned negative = (x.hi & sign) != 0;
    const unsigned exp = (x.hi >> 48) & 0x7fff;
    const wire mantissa = raw & (((wire)1 << 112) - 1);
    uint64_t want_u = 0, want_i = 0;
    if (exp >= 16383 && !(exp == 0x7fff && mantissa != 0)) {
        const unsigned scale = exp - 16383;
        if (scale >= 64) {
            want_u = negative ? 0 : UINT64_MAX;
            want_i = negative ? sign : INT64_MAX;
        } else {
            const uint64_t n = (uint64_t)((mantissa | (wire)1 << 112) >> (112 - scale));
            if (!negative) want_u = n;
            if (n >= sign) want_i = negative ? sign : INT64_MAX;
            else want_i = negative ? (uint64_t)0 - n : n;
        }
    }
    if ((uint64_t)__fixtfdi(raw) != want_i) return 11;
    if (__fixunstfdi(raw) != want_u) return 12;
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
    /* Both signs and both sides of every unbiased exponent boundary. */
    for (unsigned e = 1; e < 0x8000; ++e) {
        const uint64_t b = (uint64_t)e << 48;
        for (unsigned n = 0; n < 2; ++n) {
            const uint64_t s = n ? sign : 0;
            const int rc = check((bits){s | (b - 1), UINT64_MAX})
                         | check((bits){s | b, 0})
                         | check((bits){s | b, 1})
                         | check((bits){s | b | fraction, UINT64_MAX});
            if (rc) return rc;
        }
    }
    /* Explicit integer boundaries, not just representable neighbors. */
    for (unsigned e = 63; e <= 64; ++e) {
        const wire c = (wire)(16383 + e) << 112;
        const wire one_above = (wire)1 << (112 - e);
        const wire one_below = one_above << 1;
        const wire v[] = { c - one_below - 1, c - one_below, c - one_below + 1,
                           c, c + one_above - 1, c + one_above, c + one_above + 1 };
        for (unsigned i = 0; i < sizeof(v)/sizeof(v[0]); ++i)
            for (unsigned neg = 0; neg < 2; ++neg) {
                const int rc = check((bits){(uint64_t)(v[i] >> 64) | (neg ? sign : 0), (uint64_t)v[i]});
                if (rc) return rc;
            }
    }
    /* One-hot NaN payloads, both signs; both signed zeros. */
    for (unsigned n = 0; n < 2; ++n) {
        const uint64_t s = n ? sign : 0;
        const int z = check((bits){s, 0});
        if (z) return z;
        for (unsigned b = 0; b < 112; ++b) {
            const wire mantissa = (wire)1 << b;
            const int rc = check((bits){s | UINT64_C(0x7fff000000000000) | (uint64_t)(mantissa >> 64), (uint64_t)mantissa});
            if (rc) return rc;
        }
    }
    /* Uniform full bits + samples biased to the non-saturating interval.
       For each sampled integral value, n-eps/n/n+eps check truncation. */
    uint64_t state = UINT64_C(0x9f13d23ca8c639d1);
    for (unsigned i = 0; i < 65536; ++i) {
        const uint64_t hi = next(&state), lo = next(&state), sample = next(&state);
        const unsigned e = sample % 64;
        const uint64_t n = e == 0 ? 0 : sample & ((UINT64_C(1) << e) - 1);
        const wire center = (wire)(16383 + e) << 112 | (wire)n << (112-e);
        const wire s = (wire)(hi & sign) << 64;
        const wire a = (center - 1) | s, b = center | s, c = (center + 1) | s;
        const int rc = check((bits){hi, lo})
                     | check((bits){(uint64_t)(a >> 64), (uint64_t)a})
                     | check((bits){(uint64_t)(b >> 64), (uint64_t)b})
                     | check((bits){(uint64_t)(c >> 64), (uint64_t)c});
        if (rc) return rc;
    }
    return 0;
}
