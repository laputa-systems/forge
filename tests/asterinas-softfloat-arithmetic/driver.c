#include <stdint.h>

/* Machine ABI probe only: soft-float values are transmitted as GP bits. */
extern uint32_t add32(uint32_t, uint32_t);
extern uint32_t sub32(uint32_t, uint32_t);
extern uint32_t mul32(uint32_t, uint32_t);
extern uint32_t div32(uint32_t, uint32_t);
extern uint64_t add64(uint64_t, uint64_t);
extern uint64_t sub64(uint64_t, uint64_t);
extern uint64_t mul64(uint64_t, uint64_t);
extern uint64_t div64(uint64_t, uint64_t);

#define F32(x) UINT32_C(0x##x)
#define F64(x) UINT64_C(0x##x)
#define EQ32(code, op, a, b, expect) if (op(F32(a), F32(b)) != F32(expect)) return code
#define EQ64(code, op, a, b, expect) if (op(F64(a), F64(b)) != F64(expect)) return code
#define NAN32(code, op, a, b) do { \
    uint32_t x = op(F32(a),F32(b)); \
    if ((x & F32(7f800000)) != F32(7f800000) || !(x & F32(007fffff))) return code; \
} while (0)
#define NAN64(code, op, a, b) do { \
    uint64_t x = op(F64(a),F64(b)); \
    if ((x & F64(7ff0000000000000)) != F64(7ff0000000000000) || !(x & F64(000fffffffffffff))) return code; \
} while (0)

int run_vectors(void) {
    EQ32(11, add32, 3f800000, 3f800000, 40000000); /* 1 + 1 */
    EQ32(12, add32, 3f800000, 33800000, 3f800000); /* tie even */
    EQ32(13, add32, 7f7fffff, 7f7fffff, 7f800000); /* overflow */
    EQ32(14, add32, 80000000, 80000000, 80000000); /* signed zero */
    EQ32(15, add32, 00000001, 00000001, 00000002); /* subnormal */
    NAN32(16, add32, 7f801234, 3f800000);
    EQ32(17, mul32, c0000000, 40400000, c0c00000); /* -2 * 3 */
    EQ32(18, mul32, 00000001, 3f000000, 00000000); /* underflow */
    EQ32(19, mul32, 80000000, c0400000, 00000000); /* -0 * -3 */
    NAN32(20, mul32, 7f800000, 00000000);
    EQ32(21, div32, 3f800000, 40400000, 3eaaaaab); /* 1 / 3 */
    EQ32(22, div32, 3f800000, 80000000, ff800000); /* 1 / -0 */
    EQ32(23, div32, 80000000, 40400000, 80000000); /* -0 / 3 */
    NAN32(24, div32, 00000000, 00000000);

    EQ32(25, sub32, 40000000, 3f800000, 3f800000);
    EQ32(26, sub32, 80000000, 00000000, 80000000);
    NAN32(27, sub32, 7f800000, 7f800000);

    EQ64(31, add64, 3ff0000000000000, 3ff0000000000000, 4000000000000000);
    EQ64(32, add64, 3ff0000000000000, 3ca0000000000000, 3ff0000000000000);
    EQ64(33, add64, 7fefffffffffffff, 7fefffffffffffff, 7ff0000000000000);
    EQ64(34, add64, 8000000000000000, 8000000000000000, 8000000000000000);
    EQ64(35, add64, 0000000000000001, 0000000000000001, 0000000000000002);
    NAN64(36, add64, 7ff0000000001234, 3ff0000000000000);
    EQ64(37, mul64, c000000000000000, 4008000000000000, c018000000000000);
    EQ64(38, mul64, 0000000000000001, 3fe0000000000000, 0000000000000000);
    EQ64(39, mul64, 8000000000000000, c008000000000000, 0000000000000000);
    NAN64(40, mul64, 7ff0000000000000, 0000000000000000);
    EQ64(41, div64, 3ff0000000000000, 4008000000000000, 3fd5555555555555);
    EQ64(42, div64, 3ff0000000000000, 8000000000000000, fff0000000000000);
    EQ64(43, div64, 8000000000000000, 4008000000000000, 8000000000000000);
    NAN64(44, div64, 0000000000000000, 0000000000000000);
    EQ64(45, sub64, 4000000000000000, 3ff0000000000000, 3ff0000000000000);
    EQ64(46, sub64, 8000000000000000, 0000000000000000, 8000000000000000);
    NAN64(47, sub64, 7ff0000000000000, 7ff0000000000000);
    return 0;
}
