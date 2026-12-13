#include <stddef.h>
#include <stdint.h>
#if WORD == 32
typedef uint32_t W;
extern W math(W) __asm__("acosf");
#else
typedef uint64_t W;
extern W math(W) __asm__("acos");
#endif
extern const W vectors_begin[], vectors_end[];
static W out[64000];
int run_vectors(void) {
    size_t n=(size_t)(vectors_end-vectors_begin);
    if(n>64000) return 20;
    for(size_t i=0;i<n;i++) out[i]=math(vectors_begin[i]);
    const char *p=(const char *)out;
    size_t bytes=n*sizeof(W);
    while(bytes){
        register long a __asm__("rax")=1;
        register long fd __asm__("rdi")=1;
        register const char *src __asm__("rsi")=p;
        register size_t count __asm__("rdx")=bytes;
        __asm__ volatile("syscall":"+a"(a):"D"(fd),"S"(src),"d"(count):"rcx","r11","memory");
        if(a<=0||(size_t)a>bytes)return 21;
        p+=a; bytes-=(size_t)a;
    }
    return 0;
}
