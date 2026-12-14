#include <stdint.h>
#include <stddef.h>
typedef __uint128_t Q;
typedef struct {uint64_t alo,ahi,blo,bhi,wlo,whi;} vec;
extern const vec vectors_begin[], vectors_end[];
#ifdef TEST_POWI
extern Q __powitf2(Q,int32_t);
#elif defined(TEST_TRACKED_QUAD)
extern Q __addtf3(Q,Q,const void *);
#else
extern Q __addtf3(Q,Q);
#endif
#ifdef WRAP_NORM
extern volatile uint64_t quad_norm_hits;
#endif
static Q q(uint64_t h,uint64_t l) {return ((Q)h<<64)|l;}
static void diagnostic(uint64_t k,Q a,Q b,Q want,Q got) {
    char s[5*33]; unsigned j=0;
    const char *hex="0123456789abcdef";
    Q f[]={k,a,b,want,got};
    for(unsigned i=0;i<5;i++) {
        for(int n=124;n>=0;n-=4) s[j++]=hex[(unsigned)(f[i]>>n)&15];
        s[j++]=i==4?'\n':' ';
    }
    register long rax __asm__("rax")=1;
    register long rdi __asm__("rdi")=2;
    register char *rsi __asm__("rsi")=s;
    register long rdx __asm__("rdx")=j;
    __asm__ volatile("syscall":"+a"(rax):"D"(rdi),"S"(rsi),"d"(rdx):"rcx","r11","memory");
}
int run_vectors(void) {
#ifdef WRAP_NORM
    uint64_t hits=quad_norm_hits;
    if(__addtf3(q(0,1),q(0,2))!=q(0,3)) return 51;
    if(quad_norm_hits-hits!=2) return 52;
#endif
    for(size_t i=0;i<(size_t)(vectors_end-vectors_begin);++i) {
        const vec *v=&vectors_begin[i];
        Q a=q(v->ahi,v->alo), b=q(v->bhi,v->blo);
        Q want=q(v->whi,v->wlo);
#ifdef TEST_POWI
        Q got=__powitf2(a,(int32_t)b);
#elif defined(TEST_TRACKED_QUAD)
        /* Rust's track_caller passes this pointer as its fifth integer
           argument. The primitive must neither modify it nor its guards. */
        static const char path[] = "binary128 tracked arithmetic fixture";
        struct Location { const char *path; uint64_t len; uint32_t line, col; };
        struct { uint64_t before; struct Location loc; uint64_t after; } fixture = {
            UINT64_C(0xc6120cf19eb68bb1), {path, sizeof(path)-1, 99, 6}, UINT64_C(0x492da981bc645f31)
        };
        volatile struct Location *loc = &fixture.loc;
        volatile uint64_t *before = &fixture.before, *after = &fixture.after;
        Q got=__addtf3(a,b,&fixture.loc);
        if (*before != UINT64_C(0xc6120cf19eb68bb1) || *after != UINT64_C(0x492da981bc645f31)
            || loc->path != path || loc->len != sizeof(path)-1 || loc->line != 99 || loc->col != 6) return 53;
#else
        Q got=__addtf3(a,b);
#endif
        if(got!=want) {diagnostic(i,a,b,want,got);return 10;}
    }
    return 0;
}
