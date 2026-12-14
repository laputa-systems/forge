#include <stdint.h>
typedef struct { uint64_t lo, hi; } Quad;
typedef struct __attribute__((aligned(16))) {
    volatile uint64_t head[2];
    Quad value;
    volatile uint64_t tail[2];
} Guard;
typedef struct {
    const char *file;
    uint64_t length;
    uint32_t line, column;
} Location;
extern void forge_mul_assign(Quad *place, uint64_t low, uint64_t high, const Location *location);
static const char file[] = "original-mulassign-oracle.c";
Quad __multf3(Quad a, Quad b) {
    Guard g = { { 0x12345, 0x67890 }, a, { 0xa5b6c7, 0xd8e9f0 } };
    volatile Location loc = { file, sizeof(file)-1, 127, 31 };
    forge_mul_assign(&g.value, b.lo, b.hi, (const Location *)&loc);
    if (g.head[0] != 0x12345 || g.head[1] != 0x67890 ||
        g.tail[0] != 0xa5b6c7 || g.tail[1] != 0xd8e9f0 ||
        loc.file != file || loc.length != sizeof(file)-1 || loc.line != 127 || loc.column != 31)
        __builtin_trap();
    return g.value;
}
