typedef unsigned long size;
typedef unsigned char byte;
extern void *memcpy(void *, const void *, size);
extern void *memmove(void *, const void *, size);
extern void *memset(void *, int, size);
extern int memcmp(const void *, const void *, size);
extern size strlen(const char *);
static byte a[512] __attribute__((aligned(64))), b[512] __attribute__((aligned(64)));
static byte expected[512], original[512];
static byte pat(size i) { return (i*37U+(i>>4)*13U)^173; }
static void setup(void) { for(size i=0;i<512;i++){a[i]=expected[i]=pat(i); b[i]=original[i]=pat(i+17); } }
static int df(void){size f; __asm__ volatile ("pushfq; pop %0":"=r"(f));return (f>>10)&1;}
static long syscall6(long n, long a0, long a1, long a2, long a3, long a4, long a5){
  register long r10 __asm__("r10")=a3,r8 __asm__("r8")=a4,r9 __asm__("r9")=a5;
  long ret;
  __asm__ volatile("syscall":"=a"(ret):"a"(n),"D"(a0),"S"(a1),"d"(a2),"r"(r10),"r"(r8),"r"(r9):"rcx","r11","memory");
  return ret;
}
static int check(void) {
  for(size n=0;n<=128;n++)for(size x=0;x<32;x++)for(size y=0;y<32;y++){
    setup();
    for(size i=0;i<n;i++) expected[x+i]=original[y+i];
    if(memcpy(a+x,b+y,n)!=a+x||df())return 10;
    for(size i=0;i<512;i++) if(a[i]!=expected[i]||b[i]!=original[i])return 11;

    setup();
    for(size i=0;i<n;i++) expected[64+x+i]=pat(64+y+i);
    if(memmove(a+64+x,a+64+y,n)!=a+64+x||df())return 12;
    for(size i=0;i<512;i++)if(a[i]!=expected[i])return 13;

    setup();
    for(size i=0;i<n;i++) expected[x+i]=pat(256+y+i);
    if(memmove(a+x,a+256+y,n)!=a+x||df())return 14;
    for(size i=0;i<512;i++)if(a[i]!=expected[i])return 15;

    for(size i=0;i<n;i++) {a[x+i]=b[y+i]=pat(i);}
    if(memcmp(a+x,b+y,n)!=0)return 16;
    for(size i=0;i<n;i++){
      a[x+i]=0; b[y+i]=255;
      if(memcmp(a+x,b+y,n)!=-255||memcmp(b+y,a+x,n)!=255)return 17;
      a[x+i]=b[y+i]=pat(i);
    }
  }
  for(size n=0;n<=128;n++)for(size x=0;x<32;x++){
    static const int fills[]={0,1,127,128,255,256,-1,-128,0x12345678};
    for(size c=0;c<sizeof(fills)/sizeof(fills[0]);c++){
      setup();
      for(size i=0;i<n;i++)expected[x+i]=(byte)fills[c];
      if(memset(a+x,fills[c],n)!=a+x||df())return 18;
      for(size i=0;i<512;i++)if(a[i]!=expected[i])return 19;
    }
    for(size i=0;i<n;i++)a[x+i]=pat(i)|1;
    a[x+n]=0;
    if(strlen((char *)(a+x))!=n)return 20;
  }
  long page=syscall6(9,0,3*4096,3,0x22,-1,0);
  if(page<=0 || syscall6(10,page,4096,0,0,0,0) || syscall6(10,page+8192,4096,0,0,0,0))return 21;
  byte *end=(byte *)(page+8192);
  if(memcpy(end,end,0)!=end||memmove(end,end,0)!=end||memset(end,255,0)!=end||memcmp(end,end,0))return 22;
  for(size n=1;n<=256;n++){
    byte *start=end-n;
    for(size i=0;i<n;i++){ start[i]=pat(i)|1; b[i]=start[i]; }
    if(memcmp(start,b,n)!=0 || memcpy(a,start,n)!=a || memcmp(start,a,n)!=0)return 23;
    if(memcpy(start,b,n)!=start || memcmp(start,b,n)!=0)return 24;
    if(memset(start,0xff,n)!=start || end[-1]!=255)return 25;
    for(size i=0;i+1<n;i++) start[i]=pat(i)|1;
    end[-1]=0;
    if(strlen((char *)start)!=n-1)return 26;
    if(n>1) {
      for(size i=0;i<n;i++)start[i]=pat(i);
      if(memmove(start+1,start,n-1)!=start+1||df()||memcmp(start+1,b,0)!=0)return 27;
      for(size i=0;i+1<n;i++)if(start[i+1]!=pat(i))return 28;
    }
  }
  return 0;
}
int witness(void) {
  int result=check();
  static const char ok[]="memory providers: alignment/overlap/lexicographic/guard-page/DF witnesses passed\n";
  if(!result) syscall6(1,1,(long)ok,sizeof(ok)-1,0,0,0);
  return result;
}
