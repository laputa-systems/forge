#include <stdint.h>
#include <stdio.h>

uint64_t none_sum(const uint64_t *, unsigned long);
uint32_t none_table(unsigned long);
uint32_t none_collatz(uint64_t);
void none_copy(uint64_t *, const uint64_t *);

int main(void) {
    uint64_t v[5] = {1, 2, 3, 0xfffffffffffffffeULL, 77};
    uint64_t in[2] = {0x1111, 0x2222}, out[2] = {0, 0};
    printf("sum %llu\n", (unsigned long long)none_sum(v, 5));
    for (unsigned long i = 0; i < 16; i++)
        printf("table %lu %u\n", i, none_table(i));
    printf("collatz %u\n", none_collatz(27));
    none_copy(out, in);
    printf("copy %llx %llx\n", (unsigned long long)out[0], (unsigned long long)out[1]);
    return 0;
}
