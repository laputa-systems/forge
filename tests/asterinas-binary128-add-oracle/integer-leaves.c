typedef unsigned long u64;
typedef unsigned int u32;
typedef unsigned __int128 u128;

extern int leaf_sub_i32(int, int);
extern u32 leaf_sub_u32(u32, u32);
extern u128 leaf_sub_u128(u128, u128);
extern u32 leaf_clz_u128(u128);
extern _Bool leaf_lt_u128(const u128 *, const u128 *);
extern _Bool leaf_gt_u128(const u128 *, const u128 *);
extern _Bool leaf_ge_u128(const u128 *, const u128 *);

static u64 next(u64 *state) {
    u64 x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    return *state = x;
}

static u128 pack(u64 lo, u64 hi) { return (u128)hi << 64 | lo; }

static u32 clz(u64 lo, u64 hi) {
    if (hi) return (u32)__builtin_clzl(hi);
    if (lo) return 64 + (u32)__builtin_clzl(lo);
    return 128;
}

static int check(u64 lo, u64 hi, u64 other_lo, u64 other_hi) {
    const u128 a = pack(lo, hi), b = pack(other_lo, other_hi);
    const u32 expected_sub32 = (u32)lo - (u32)other_lo;
    const u64 borrow = lo < other_lo;
    const int order = hi == other_hi
        ? (lo > other_lo) - (lo < other_lo)
        : (hi > other_hi) - (hi < other_hi);
    if ((u32)leaf_sub_i32((int)(u32)lo, (int)(u32)other_lo) != expected_sub32) return 11;
    if (leaf_sub_u32((u32)lo, (u32)other_lo) != expected_sub32) return 12;
    const u128 sub = leaf_sub_u128(a, b);
    if ((u64)sub != lo - other_lo || (u64)(sub >> 64) != hi - other_hi - borrow) return 13;
    if (leaf_clz_u128(a) != clz(lo, hi)) return 14;
    if (leaf_lt_u128(&a, &b) != (order < 0)) return 15;
    if (leaf_gt_u128(&a, &b) != (order > 0)) return 16;
    if (leaf_ge_u128(&a, &b) != (order >= 0)) return 17;
    return 0;
}

int run_vectors(void) {
    const u64 edges[] = {
        0, 1, 2, 0x7fffffff, 0x80000000, 0xffffffff,
        0x100000000, 0x7fffffffffffffff, 0x8000000000000000, ~0UL
    };
    for (u32 i = 0; i < 10; ++i)
        for (u32 j = 0; j < 10; ++j)
            for (u32 k = 0; k < 10; ++k)
                for (u32 l = 0; l < 10; ++l) {
                    int rc = check(edges[i], edges[j], edges[k], edges[l]);
                    if (rc) return rc;
                }
    for (u32 bit = 0; bit < 64; ++bit) {
        int rc = check(1UL << bit, 0, 0, 0) | check(0, 1UL << bit, 0, 0);
        if (rc) return rc;
    }
    u64 state = 0xd89d11c304a771c9UL;
    for (u32 i = 0; i < 65536; ++i) {
        const u64 lo = next(&state), hi = next(&state), other_lo = next(&state);
        const u64 other_hi = i & 1 ? hi : next(&state);
        int rc = check(lo, hi, other_lo, other_hi);
        if (rc) return rc;
    }
    return 0;
}
