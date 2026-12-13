typedef unsigned long u64;
typedef unsigned int u32;
typedef unsigned __int128 u128;

struct norm_result {
    int exponent;
    u128 significand;
};

_Static_assert(__builtin_offsetof(struct norm_result, significand) == 16, "sret layout");
_Static_assert(sizeof(struct norm_result) == 32, "sret size");

extern struct norm_result normalize(u128)
    __asm__("_RNvXs1_NtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7support12float_traitsC4f128NtB5_5Float9normalize");

static u64 next(u64 *state) {
    u64 x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    return *state = x;
}

static int check(u64 lo, u64 hi) {
    const u32 clz = hi ? (u32)__builtin_clzl(hi) : 64 + (u32)__builtin_clzl(lo);
    const u32 shift = clz - 15;
    const struct norm_result actual = normalize((u128)hi << 64 | lo);
    const u64 expected_lo = shift < 64 ? lo << shift : 0;
    const u64 expected_hi = shift == 0 ? hi
        : shift < 64 ? hi << shift | lo >> (64 - shift) : lo << (shift - 64);
    if (actual.exponent != 1 - (int)shift) return 21;
    if ((u64)actual.significand != expected_lo) return 22;
    if ((u64)(actual.significand >> 64) != expected_hi) return 23;
    return 0;
}

int run_vectors(void) {
#ifdef CHECK_OVERFLOW_TRAP
    const struct norm_result impossible = normalize((u128)1 << 127);
    return (int)impossible.significand;
#else
    // Actual calls normalize nonzero subnormal significands (112 bits).
    for (u32 bit = 0; bit < 112; ++bit) {
        const u64 lo = bit < 64 ? 1UL << bit : 0;
        const u64 hi = bit >= 64 ? 1UL << (bit - 64) : 0;
        const int rc = check(lo, hi);
        if (rc) return rc;
    }
    u64 state = 0xaf68cd20e173b6d9UL;
    for (u32 i = 0; i < 65536; ++i) {
        const u64 lo = next(&state) | 1;
        const u32 bits = i % 49;
        const u64 hi = next(&state) & ((1UL << bits) - 1);
        const int rc = check(lo, hi);
        if (rc) return rc;
    }
    return 0;
#endif
}
