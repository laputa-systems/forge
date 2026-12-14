#include <cpuid.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
extern void query(uint32_t, uint32_t, uint32_t *);
extern void query_other_form(uint32_t, uint32_t *);
int main(void) {
    uint32_t inputs[][2] = {{0,0},{1,0},{2,0},{7,0},{7,1},{7,2},{0xd,0},{0xd,1},{0x40000000,0},{0x80000000,0},{0x80000001,0},{0xffffffff,0}};
    for (unsigned i=0; i<sizeof(inputs)/sizeof(inputs[0]); ++i) {
        uint32_t want[4], got[4], leaf=inputs[i][0], sub=inputs[i][1];
        __cpuid_count(leaf, sub, want[0], want[1], want[2], want[3]);
        query(leaf, sub, got);
        if (memcmp(want,got,sizeof got)) {
            fprintf(stderr, "%08x:%u want %08x %08x %08x %08x got %08x %08x %08x %08x\n",
                    leaf,sub,want[0],want[1],want[2],want[3],got[0],got[1],got[2],got[3]);
            return 1;
        }
        if (!sub) {
            query_other_form(leaf, got);
            if (memcmp(want,got,sizeof got)) return 2;
        }
    }
    puts("12 direct and 9 noncanonical raw CPUID queries matched all four registers");
    return 0;
}
