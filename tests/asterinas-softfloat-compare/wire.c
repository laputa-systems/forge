#include <stdint.h>
#include <stdio.h>
#include <string.h>
extern unsigned cmp32(uint32_t, uint32_t);
extern unsigned cmp64(uint64_t, uint64_t);
static const uint32_t edge32[] = {0,1,0x007fffff,0x00800000,0x3f800000,0x7f7fffff,0x7f800000,0x7f800001,0x7fc00001,0x7fffffff};
static const uint64_t edge64[] = {0,1,0x000fffffffffffff,0x0010000000000000,0x3ff0000000000000,0x7fefffffffffffff,0x7ff0000000000000,0x7ff0000000000001,0x7ff8000000000001,0x7fffffffffffffff};
#define MASK(a,b) (((a)==(b)) | (((a)!=(b))<<1) | (((a)<(b))<<2) | (((a)<=(b))<<3) | (((a)>(b))<<4) | (((a)>=(b))<<5) | ((!un)<<6) | (un<<7))
#define CHECK_IMPL(name, candidate, U, T) \
    static int name(U a, U b) { \
        T af, bf; \
        memcpy(&af,&a,sizeof(a)); \
        memcpy(&bf,&b,sizeof(b)); \
        int un = __builtin_isnan(af) || __builtin_isnan(bf); \
        unsigned got=candidate(a,b); \
        unsigned expected=MASK(af,bf); \
        if(got!=expected) { \
            fprintf(stderr,"%s %llx %llx expected=%02x got=%02x\n", #name, (unsigned long long)a,(unsigned long long)b,expected,got); \
            return 1; \
        } \
        return 0; \
    }

CHECK_IMPL(test32,cmp32,uint32_t,float)
CHECK_IMPL(test64,cmp64,uint64_t,double)
static uint64_t bits(void) {
    static uint64_t rng = UINT64_C(0x50464843);
    rng ^= rng << 13;
    rng ^= rng >> 7;
    rng ^= rng << 17;
    return rng;
}
int main(void) {
    for (unsigned i=0;i<20;i++)
      for (unsigned j=0;j<20;j++) {
        if(test32(edge32[i/2] | (uint32_t)(i%2)<<31,edge32[j/2] | (uint32_t)(j%2)<<31)) return 1;
        if(test64(edge64[i/2] | (uint64_t)(i%2)<<63,edge64[j/2] | (uint64_t)(j%2)<<63)) return 1;
      }
    for (unsigned i=0;i<100000;i++) {
        uint64_t a=bits(), b=bits();
        if(test32(a,b) || test64(a,b)) return 1;
    }
    puts("compare: each width 100400 signed IEEE pairs x 8 predicates passed");
    return 0;
}

