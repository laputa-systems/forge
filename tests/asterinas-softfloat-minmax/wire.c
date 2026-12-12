#include <stdint.h>
#include <stdio.h>
#include <string.h>
extern uint32_t min32(uint32_t,uint32_t), max32(uint32_t,uint32_t), sign32(uint32_t,uint32_t);
extern uint64_t min64(uint64_t,uint64_t), max64(uint64_t,uint64_t), sign64(uint64_t,uint64_t);
#define CHECKER(name,T,F,SIGN,INF,Q,MIN,MAX,COPY) \
static int name(T a,T b) { \
  T aa=a&~(T)SIGN,bb=b&~(T)SIGN,lo,hi; \
  if (aa>INF && bb>INF) lo=hi=a|Q; \
  else if(aa>INF) lo=hi=b; \
  else if(bb>INF) lo=hi=a; \
  else if((aa|bb)==0) {lo=a|b; hi=a&b;} \
  else { F fa,fb; memcpy(&fa,&a,sizeof(fa));memcpy(&fb,&b,sizeof(fb));lo=fa>fb?b:a;hi=fa>fb?a:b;} \
  if(MIN(a,b)!=lo || MAX(a,b)!=hi || COPY(a,b)!=(aa|(b&(T)SIGN))) {fprintf(stderr,"mismatch %llx %llx\n",(unsigned long long)a,(unsigned long long)b);return 1;} \
  return 0; \
}
CHECKER(check32,uint32_t,float,UINT32_C(0x80000000),UINT32_C(0x7f800000),UINT32_C(0x00400000),min32,max32,sign32)
CHECKER(check64,uint64_t,double,UINT64_C(0x8000000000000000),UINT64_C(0x7ff0000000000000),UINT64_C(0x0008000000000000),min64,max64,sign64)
static uint64_t rng=0x7aaeead9;
static uint64_t next(void){rng^=rng<<13;rng^=rng>>7;rng^=rng<<17;return rng;}
int main(void){
 const uint32_t x[]={0,1,0x3f800000,0x7f800000,0x7f800011,0x7fc01234};
 const uint64_t y[]={0,1,0x3ff0000000000000ULL,0x7ff0000000000000ULL,0x7ff0000000000011ULL,0x7ff8000000001234ULL};
 for(unsigned i=0;i<12;i++)for(unsigned j=0;j<12;j++)if(check32(x[i/2]|((uint32_t)(i&1)<<31),x[j/2]|((uint32_t)(j&1)<<31))||check64(y[i/2]|((uint64_t)(i&1)<<63),y[j/2]|((uint64_t)(j&1)<<63)))return 1;
 for(unsigned i=0;i<10000;i++){uint64_t a=next(),b=next();if(check32((uint32_t)a,(uint32_t)b)||check64(a,b))return 1;}
 puts("min/max/copysign: 10144 pairs per width passed");
 return 0;
}
