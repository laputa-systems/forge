/* No host quad, libc, or decimal conversions: compare IEEE magnitudes by limb. */
#include <stdint.h>

typedef unsigned __int128 wire;
typedef struct { uint64_t hi, lo; } bits;
_Static_assert(sizeof(long) == 8, "x86-64-none compare result is signed isize");

#ifdef RUST_WORKERS
extern uint8_t cmp_worker(wire, wire)
    __asm__("_RINvNtNtCs2aF6zGDbjex_17compiler_builtins5float3cmp3cmpC4f128EB6_");
extern uint8_t unord_worker(wire, wire)
    __asm__("_RINvNtNtCs2aF6zGDbjex_17compiler_builtins5float3cmp5unordC4f128EB6_");
#else
extern long __eqtf2(wire, wire);
extern long __getf2(wire, wire);
extern long __gttf2(wire, wire);
extern long __letf2(wire, wire);
extern long __lttf2(wire, wire);
extern long __netf2(wire, wire);
extern long __unordtf2(wire, wire);

#endif

static const uint64_t sign = UINT64_C(0x8000000000000000);
static const uint64_t infinity = UINT64_C(0x7fff000000000000);
static const uint64_t fraction = UINT64_C(0x0000ffffffffffff);
static wire pack(bits a) { return (wire)a.hi << 64 | a.lo; }

/* Distinguish IEEE ordering from the arbitrary integral return convention. */
static int ieee(bits a, bits b) {
    unsigned sa = (a.hi & sign) != 0;
    unsigned sb = (b.hi & sign) != 0;
    a.hi &= ~sign;
    b.hi &= ~sign;
    if ((a.hi & infinity) == infinity && ((a.hi & fraction) || a.lo)) return 2;
    if ((b.hi & infinity) == infinity && ((b.hi & fraction) || b.lo)) return 2;
    if (!(a.hi | b.hi | a.lo | b.lo)) return 0;
    if (sa != sb) return sa ? -1 : 1;
    int magnitude;
    if (a.hi != b.hi) magnitude = a.hi < b.hi ? -1 : 1;
    else if (a.lo != b.lo) magnitude = a.lo < b.lo ? -1 : 1;
    else magnitude = 0;
    return sa ? -magnitude : magnitude;
}

static int check(bits a, bits b) {
    const int cmp = ieee(a, b);
#ifdef RUST_WORKERS
    /* Private Rust result is an enum discriminant in AL, not the C isize. */
#ifdef WRONG_LIMB_ORDER
    const wire x = pack((bits){a.lo, a.hi}), y = pack((bits){b.lo, b.hi});
#else
    const wire x = pack(a), y = pack(b);
#endif
#ifdef WRONG_ENUM_CONTRACT
    if (cmp_worker(x, y) != (uint8_t)(cmp == 2 ? 1 : cmp)) return 21;
#else
    const uint8_t tag = cmp == 2 ? 3 : (uint8_t)(cmp + 1);
    if (cmp_worker(x, y) != tag) return 21;
#endif
    if (unord_worker(x, y) != (cmp == 2)) return 22;
#else
    const long lt = cmp == 2 ? 1 : cmp;
    const long gt = cmp == 2 ? -1 : cmp;
    const long unordered = cmp == 2;
    const wire x = pack(a), y = pack(b);
    if (__eqtf2(x, y) != lt) return 11;
    if (__getf2(x, y) != gt) return 12;
    if (__gttf2(x, y) != gt) return 13;
    if (__letf2(x, y) != lt) return 14;
    if (__lttf2(x, y) != lt) return 15;
    if (__netf2(x, y) != lt) return 16;
    if (__unordtf2(x, y) != unordered) return 17;
#endif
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
    const bits edge[] = {
        {0, 0}, {0, 1}, {0, UINT64_MAX}, {fraction, UINT64_MAX},
        {UINT64_C(0x0001000000000000), 0}, {UINT64_C(0x3ffeffffffffffff), UINT64_MAX},
        {UINT64_C(0x3fff000000000000), 0}, {UINT64_C(0x3fff000000000000), 1},
        {UINT64_C(0x7ffeffffffffffff), UINT64_MAX}, {infinity, 0},
        {infinity, 1}, {infinity | 1, 0}, {infinity | (fraction >> 1), 0},
        {infinity | UINT64_C(0x0000800000000000), 0},
        {infinity | fraction, UINT64_MAX}
    };
    for (unsigned i = 0; i < sizeof(edge)/sizeof(edge[0]); ++i)
        for (unsigned j = 0; j < sizeof(edge)/sizeof(edge[0]); ++j)
            for (unsigned variants = 0; variants < 4; ++variants) {
                bits a = edge[i], b = edge[j];
                if (variants & 1) a.hi ^= sign;
                if (variants & 2) b.hi ^= sign;
                const int rc = check(a, b);
                if (rc) return rc;
            }
    for (unsigned e = 1; e < 0x7fff; ++e) {
        const uint64_t base = (uint64_t)e << 48;
        bits below = {base - 1, UINT64_MAX}, a = {base, 0}, above = {base, 1};
        for (unsigned negative = 0; negative < 2; ++negative) {
            const int rc = check(a, a) | check(a, below) | check(below, a)
                         | check(a, above) | check(above, a);
            if (rc) return rc;
            below.hi ^= sign;
            a.hi ^= sign;
            above.hi ^= sign;
        }
    }
    for (unsigned bit = 0; bit < 112; ++bit)
        for (unsigned negative = 0; negative < 2; ++negative) {
            const bits nan = {infinity | (negative ? sign : 0)
                | (bit >= 64 ? UINT64_C(1) << (bit - 64) : 0),
                bit < 64 ? UINT64_C(1) << bit : 0};
            const bits zero = {0, 0};
            const int rc = check(nan, zero) | check(zero, nan) | check(nan, nan);
            if (rc) return rc;
        }
    uint64_t state = UINT64_C(0xd68a6873fa0e8ef3);
    for (unsigned i = 0; i < 65536; ++i) {
        const bits a = {next(&state), next(&state)}, b = {next(&state), next(&state)};
        const int rc = check(a, b) | check(b, a);
        if (rc) return rc;
    }
    return 0;
}
