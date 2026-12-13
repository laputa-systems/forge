// SPDX-License-Identifier: MIT OR Apache-2.0
#include <stdint.h>

typedef __uint128_t quad;
extern quad call(uint64_t);

static quad expected(uint64_t bits) {
    // For signed input use unsigned subtraction to avoid INT64_MIN UB.
    unsigned sign = (INT_CASE == 1) && (bits >> 63);
#ifdef WRONG_SIGN
    sign = (INT_CASE != 1) && (bits >> 63);
#endif
    const uint64_t magnitude = sign ? UINT64_C(0) - bits : bits;
    if (!magnitude) return 0;
    // Locate the highest set bit by shifting, not by mirroring Rust's clz.
    unsigned p = 0;
    for (uint64_t q = magnitude; q > 1; q >>= 1) ++p;
    const quad fraction = (quad)(magnitude ^ (UINT64_C(1) << p)) << (112 - p);
    // 64 source bits fit exactly in the 113-bit significand. No rounding.
    return ((quad)sign << 127) | ((quad)(16383 + p) << 112) | fraction;
}

int test_main(void) {
    unsigned count = 0;
#define CHECK(x) do { uint64_t u = (x); ++count; if (call(u) != expected(u)) return 11; } while (0)
    for (unsigned e = 0; e < 64; ++e) {
        const uint64_t power = UINT64_C(1) << e;
        for (unsigned i = 0; i < 16; ++i) {
            CHECK(power + i); CHECK(power - i);
        }
    }
    uint64_t state = UINT64_C(0x7b26c342dd955107);
    for (unsigned i = 0; i < 100000; ++i) {
        state ^= state << 13; state ^= state >> 7; state ^= state << 17;
        CHECK(state);
    }
    return count != 102048;
}
