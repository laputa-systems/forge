#include <stdint.h>
#include <stdio.h>

// Test the x86_64-unknown-none *machine* ABI: floats travel as IEEE bits
// in GP registers and, after six register arguments, integer stack slots.
extern uint32_t soft_abs32(uint32_t);
extern uint64_t soft_abs64(uint64_t);
extern uint32_t soft_rust_abs32(uint32_t);
extern uint64_t soft_rust_abs64(uint64_t);
extern uint64_t soft_spill64(uint64_t, uint32_t, uint64_t, uint64_t,
                             uint64_t, uint64_t, uint64_t);

#define TEST(T,run,x) do { \
  T mag = (x), mask = (T)1 << (8 * sizeof(T) - 1); \
  for (int sign = 0; sign < 2; ++sign) { \
    T arg = mag | (sign ? mask : 0); \
    T got = (run)(arg); \
    if (got != mag) { fprintf(stderr, #run ": got %llx want %llx\n", \
       (unsigned long long)got, (unsigned long long)mag); return 1; } \
  } \
} while (0)
static uint64_t spill(uint64_t bits) {
   return soft_spill64(1, UINT32_C(0x80000000), 3,
       UINT64_C(0x3ff0000000000000), 5, 6, bits);
}
int main(void) {
    const uint32_t f32[] = {0, 1, 0x3fc00000, 0x7f7fffff, 0x7f800000,
                            0x7fc01234, 0x7f801234};
    const uint64_t f64[] = {0, 1, 0x3ff8000000000000, 0x7fefffffffffffff,
                            0x7ff0000000000000, 0x7ff8000000001234, 0x7ff0000000001234};
    for (unsigned i=0; i<sizeof(f32)/sizeof(f32[0]); ++i) {
        TEST(uint32_t, soft_abs32, f32[i]);
        TEST(uint32_t, soft_rust_abs32, f32[i]);
    }
    for (unsigned i=0; i<sizeof(f64)/sizeof(f64[0]); ++i) {
        TEST(uint64_t, soft_abs64, f64[i]);
        TEST(uint64_t, soft_rust_abs64, f64[i]);
        TEST(uint64_t, spill, f64[i]);
    }
    // Negative input control: wrong register/argument order must not pass.
    if (soft_spill64(3, UINT32_C(0x80000000), 1,
          UINT64_C(0x3ff0000000000000), 5, 6, 0) != UINT64_C(0x7ff80000000000ee)) return 2;
    puts("70 signed/unsigned IEEE bit cases, mixed GPR/stack and bad-argument control pass");
    return 0;
}
