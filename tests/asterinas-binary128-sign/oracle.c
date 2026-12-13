/* SPDX-License-Identifier: MIT OR Apache-2.0 */
#include <stdint.h>
typedef __uint128_t Bits;
extern Bits call_abs(Bits);
extern Bits call_copy(Bits, Bits);
static const Bits sign=(Bits)1<<127, quiet=(Bits)1<<111, frac=((Bits)1<<112)-1;
static uint64_t state=0x8123456489183ed2ULL;
static uint64_t draw(void) {
    uint64_t x=state; x^=x>>12; x^=x<<25; x^=x>>27; state=x;
    return x*0x2545f4914f6cdd1dULL;
}
int test_main(void) {
    const Bits donor_mag[]={0,1,frac,(Bits)1<<112,((Bits)0x7fff<<112)-1,
        (Bits)0x7fff<<112,((Bits)0x7fff<<112)|1,((Bits)0x7fff<<112)|quiet|0xdeadbeef};
    unsigned n=0;
    for(unsigned e=0;e<32768;e++) {
        const Bits payloads[]={0,1,frac,draw()};
        for (unsigned p=0;p<4;p++)
        for (unsigned xs=0;xs<2;xs++)
        for (unsigned ys=0;ys<2;ys++,n++) {
            const Bits mag=((Bits)e<<112)|payloads[p], y=donor_mag[(n/4)%8]|(ys?sign:0);
            const Bits x=mag|(xs?sign:0);
            Bits want_a=x%sign, want_c=want_a+(y>=sign?sign:0);
#ifdef WRONG_SIGN
            want_c=want_a+(x>=sign?sign:0);
#endif
#ifdef WRONG_QUIET
            if(e==32767 && payloads[p]!=0) {want_a|=quiet;want_c|=quiet;}
#endif
            if(call_abs(x)!=want_a)return 11;
            if(call_copy(x,y)!=want_c)return 12;
        }
    }
    return 0;
}
