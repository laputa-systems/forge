/* SPDX-License-Identifier: MIT OR Apache-2.0 */
#include <stdint.h>

typedef struct __attribute__((aligned(16))) { uint64_t lo, hi; } Quad;
extern _Bool check_nan(uint64_t, uint64_t) __asm__(ORIGINAL_NAN);
extern _Bool check_inf(uint64_t, uint64_t) __asm__(ORIGINAL_INF);
extern _Bool check_ne(const Quad *, const Quad *) __asm__(ORIGINAL_NE);
extern _Bool check_lt(const Quad *, const Quad *) __asm__(ORIGINAL_LT);

#define SIGN UINT64_C(0x8000000000000000)
#define EXP UINT64_C(0x7fff000000000000)
static int is_nan(Quad q) { return (q.hi & EXP) == EXP && ((q.hi & ~(EXP | SIGN)) || q.lo); }
static int is_inf(Quad q) { return (q.hi & ~SIGN) == EXP && q.lo == 0; }
static int is_zero(Quad q) { return !(q.hi & ~SIGN) && !q.lo; }

static int verify(Quad a, Quad b) {
    const int unordered = is_nan(a) || is_nan(b);
    const int both_zero = is_zero(a) && is_zero(b);
    const int same = a.hi == b.hi && a.lo == b.lo;
    const int raw_lt = a.hi < b.hi || (a.hi == b.hi && a.lo < b.lo);
    const int lt = unordered || both_zero || same ? 0
        : (a.hi ^ b.hi) & SIGN ? (a.hi & SIGN) != 0
        : a.hi & SIGN ? !raw_lt : raw_lt;
    const volatile Quad *av = &a, *bv = &b;
    const Quad saved_a = a, saved_b = b;
    if (check_nan(a.lo, a.hi) != is_nan(a) || check_nan(b.lo, b.hi) != is_nan(b)) return 1;
    if (check_inf(a.lo, a.hi) != is_inf(a) || check_inf(b.lo, b.hi) != is_inf(b)) return 2;
    if (check_ne(&a, &b) != (unordered || (!both_zero && !same))) return 3;
    if (check_lt(&a, &b) != lt) return 4;
    if (av->lo != saved_a.lo || av->hi != saved_a.hi ||
        bv->lo != saved_b.lo || bv->hi != saved_b.hi) return 5;
    return 0;
}

static uint64_t next(void) {
    static uint64_t x = UINT64_C(0x197a7dc5736db96f);
    x ^= x << 13; x ^= x >> 7; x ^= x << 17;
    return x;
}

int probe_main(void) {
    const Quad edge[] = {
        {0, 0}, {0, SIGN}, {0, EXP}, {0, EXP | SIGN}, {1, EXP}, {1, EXP | SIGN},
        {0, EXP | (UINT64_C(1) << 47)}, {0, EXP | SIGN | (UINT64_C(1) << 47)},
        {1, 0}, {1, SIGN}, {UINT64_MAX, UINT64_C(0x0000ffffffffffff)},
        {0, UINT64_C(0x0001000000000000)}, {0, UINT64_C(0x3fff000000000000)},
        {0, UINT64_C(0xbfff000000000000)}, {UINT64_MAX, EXP - 1}, {UINT64_MAX, SIGN | (EXP - 1)},
    };
    for (unsigned i = 0; i < sizeof(edge) / sizeof(*edge); ++i) {
        for (unsigned j = 0; j < sizeof(edge) / sizeof(*edge); ++j) {
            int r = verify(edge[i], edge[j]);
            if (r) return r;
        }
    }
    for (unsigned i = 0; i < 112; ++i) {
        Quad a = {i < 64 ? UINT64_C(1) << (i % 64) : 0,
                  EXP | (i >= 64 ? UINT64_C(1) << (i - 64) : 0)};
        Quad b = a;
        b.hi |= SIGN;
        int r = verify(a, b);
        if (r) return r;
    }
    for (unsigned i = 0; i < 262144; ++i) {
        Quad a, b;
        a.lo = next(); a.hi = next(); b.lo = next(); b.hi = next();
        switch (i & 3) {
            case 0: b = a; break;
            case 1: b.hi = a.hi; break;
            case 2: a.hi |= EXP; break;
        }
        int r = verify(a, b);
        if (r) return r;
    }
    return 0;
}
