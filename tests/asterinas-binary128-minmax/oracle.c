/* SPDX-License-Identifier: MIT OR Apache-2.0 */
#include <stdbool.h>
#include <stdint.h>
typedef __uint128_t Bits;
extern Bits native_min(Bits, Bits), native_max(Bits, Bits);

static const Bits sign=(Bits)1<<127, quiet=(Bits)1<<111, inf=(Bits)0x7fff<<112;
static bool isnan_bits(Bits v) { return (v & ~sign) > inf; }
static Bits canon(Bits v) { return isnan_bits(v) ? v | quiet : v; }
static bool less(Bits a, Bits b) {
    if (isnan_bits(a) || isnan_bits(b) || ((a|b)&~sign)==0) return false;
    const Bits ka = a&sign ? ~a : a|sign, kb = b&sign ? ~b : b|sign;
    return ka < kb;
}
static Bits minref(Bits a, Bits b) {
#ifdef WRONG_ZERO
    if (((a|b)&~sign)==0) return (a|b)&sign;
#endif
    return canon(isnan_bits(b)||less(a,b) ? a : b);
}
static Bits maxref(Bits a, Bits b) {
#ifdef WRONG_NAN
    if (isnan_bits(a) && isnan_bits(b)) return canon(a);
#endif
    return canon(isnan_bits(a)||less(a,b) ? b : a);
}
static int check(Bits a, Bits b) {
    if (native_min(a,b) != minref(a,b)) return 11;
    if (native_max(a,b) != maxref(a,b)) return 12;
    return 0;
}
static uint64_t state=0x61b9f3a4d2e7c85ULL;
static uint64_t next(void) {
    uint64_t v=state; v^=v>>12; v^=v<<25; v^=v>>27; state=v;
    return v*0x2545f4914f6cdd1dULL;
}
static Bits raw(void) { const uint64_t hi=next(),lo=next(); return (Bits)hi<<64|lo; }
int test_main(void) {
    const Bits e[] = {0,sign,1,sign|1,quiet-1,sign|(quiet-1), 2*quiet-1,
        sign|(2*quiet-1),2*quiet, sign|2*quiet, (Bits)0x3fff<<112,
        sign|((Bits)0x3fff<<112), inf-1, sign|(inf-1), inf, sign|inf,
        inf|1, sign|inf|2, inf|quiet|3, sign|inf|quiet|4};
    for (unsigned i=0;i<sizeof e/sizeof *e;i++)
        for(unsigned j=0;j<sizeof e/sizeof *e;j++) {
            int r=check(e[i],e[j]); if(r)return r;
        }
    for (unsigned i=0;i<200000;i++) {
        Bits a=raw(),b=raw();
        int r=check(a,b); if(r)return r;
        r=check(a,(b & ~sign)|inf|1); if(r)return r;
        r=check((a & ~sign)|inf|1,b); if(r)return r;
        r=check((a&sign)|inf|(a&(2*quiet-1))|1,(b&sign)|inf|(b&(2*quiet-1))|1); if(r)return r;
        r=check(a,a ^ (Bits)1); if(r)return r;
    }
    return 0;
}
