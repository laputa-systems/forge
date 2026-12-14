import math, random, struct
U64=(1<<64)-1
int_width={f'{s}{w}':w for s in 'iu' for w in (8,16,32,64,128)}
int_width.update(isize=64,usize=64)
fmt={32:'f',64:'d'}
ctype={'f32':'uint32_t','f64':'uint64_t','i128':'__int128','u128':'unsigned __int128','isize':'int64_t','usize':'uint64_t'}
ctype.update({f'{s}{w}':f'{"u" if s=="u" else ""}int{w}_t' for s in 'iu' for w in (8,16,32,64)})
def decode(w,b): return struct.unpack('>'+fmt[w],b.to_bytes(w//8,'big'))[0]
def encode(w,x): 
 try: return int.from_bytes(struct.pack('>'+fmt[w],x),'big')
 except OverflowError: return sign(w,x)|inf(w)
def sign(w,x): return (math.copysign(1,x)<0)<<(w-1)
def inf(w): return {32:0x7f800000,64:0x7ff0000000000000}[w]
def intfloat(w,x):
 s=(x<0)<<(w-1); x=abs(x)
 frac, bias={32:(23,127),64:(52,1023)}[w]
 if not x: return 0
 p=x.bit_length()-1; sh=p-frac
 if sh<=0: m=x<<-sh
 else:
  m,r=divmod(x,1<<sh)
  h=1<<(sh-1)
  m+=r>h or (r==h and bool(m&1))
  if m==1<<(frac+1): m>>=1; p+=1
 if p>bias: return s|inf(w)
 return s|((p+bias)<<frac)|(m&((1<<frac)-1))
def cint(v,w):
 v&=(1<<w)-1
 if w<=64:return f'UINT64_C(0x{v:x})'
 return f'((U128)UINT64_C(0x{v>>64:x})<<64 | UINT64_C(0x{v&U64:x}))'
def masking(w):return (1<<w)-1
def np(w, threshold, radius=2):
 b=encode(w,threshold)
 return (v for v in range(max(b-radius,0), min(b+radius,masking(w))+1))
def fcases(w):
 maxf=inf(w)-1; minnormal=0x00800000 if w==32 else 0x0010000000000000
 b={0,1,minnormal-1,minnormal,maxf,inf(w),inf(w)+1,inf(w)+(minnormal>>1)+1,masking(w)//2}
 # Values around every power-of-two saturation threshold, fractional truncation zero and +/- one.
 for e in (0,7,8,15,16,31,32,63,64,127,128):
  b.update(np(w,float(1<<e)))
 for f in (0.5,0.99,1.5,1.99,float(1+(2**-24)),2**-149,2**-150):
  b.update(np(w,f))
 return sorted({x|s for x in b for s in (0,1<<(w-1))}|{rng.getrandbits(w) for _ in range(256)})
def icases(src):
 w=int_width[src]; signed=src[0]=='i'
 lo=-(1<<(w-1)) if signed else 0
 hi=(1<<(w-1))-1 if signed else masking(w)
 s={lo,lo+1,-2,-1,0,1,2,hi-1,hi}
 for e in (23,24,25,52,53,54,63,64,127,128):
  for dx in (-3,-2,-1,0,1,2,3):
   s.add((1<<e)+dx);s.add(-((1<<e)+dx))
 s.update(rng.randrange(lo,hi+1) for _ in range(256))
 return sorted(x for x in s if lo<=x<=hi)
rng=random.Random(0x43415354)
fc={w:fcases(w) for w in (32,64)}
ic={it:icases(it) for it in int_width}
groups=[(ft,it,fc[int(ft[1:])]) for ft in ['f32','f64'] for it in int_width]+[(it,ft,ic[it]) for it in int_width for ft in ['f32','f64']]+[('f32','f64',fc[32]),('f64','f32',fc[64])]
groups = [(s,d,v) for s,d,v in groups if s in ("f32","f64") and d not in ("f32","f64","i128","u128")]
def expected(s,d,x):
 if s[0]!='f':return intfloat(int(d[1:]),x),False
 v=decode(int(s[1:]),x)
 if d[0]=='f':return (0,True) if math.isnan(v) else (encode(int(d[1:]),v),False)
 w=int_width[d]; signed=d[0]=='i'
 lo=-(1<<(w-1)) if signed else 0
 hi=(1<<(w-1))-1 if signed else masking(w)
 return (0 if math.isnan(v) else hi if v>=hi else lo if v<=lo else math.trunc(v)),False
with open('driver.c','w') as f:
 f.write("""#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
typedef unsigned __int128 U128;
struct pair { U128 arg, expected; int nan; };
static int fail(const char *name, U128 arg, U128 got, U128 expected) {
  fprintf(stderr,"%s arg=%016" PRIx64 "%016" PRIx64 " got=%016" PRIx64 "%016" PRIx64 " expected=%016" PRIx64 "%016" PRIx64 "\\n",name,(uint64_t)(arg>>64),(uint64_t)arg,(uint64_t)(got>>64),(uint64_t)got,(uint64_t)(expected>>64),(uint64_t)expected);return 1;
}
int main(void) {
size_t count=0;
""")
 for s,d,vs in groups:
  src_width=(int(s[1:]) if s[0]=='f' else int_width[s])
  dst_width=(int(d[1:]) if d[0]=='f' else int_width[d])
  name=f'cast_{s}_{d}'
  f.write(f'{{ extern {ctype[d]} {name}({ctype[s]});\n')
  f.write('static const struct pair vs[] = {\n')
  for x in vs:
   y,nan=expected(s,d,x)
   f.write(f'{{{cint(x,src_width)},{cint(y,dst_width)},{int(nan)}}},\n')
  f.write('};\nfor(size_t i=0;i<sizeof(vs)/sizeof(vs[0]);++i) {\n')
  f.write(f'U128 got=(U128){name}(({ctype[s]})vs[i].arg)&{cint(masking(dst_width),dst_width)};\n')
  if d[0]=='f':
   f.write(f'if(vs[i].nan) {{ if((got&{cint(masking(dst_width-1),dst_width)})<={cint(inf(dst_width),dst_width)}) return fail("{name}",vs[i].arg,got,vs[i].expected); }} else\n')
  f.write(f'if(got!=vs[i].expected) return fail("{name}",vs[i].arg,got,vs[i].expected);\ncount++;\n}}}}\n')
 f.write('printf("cast wire: %zu cases pass\\n",count); return 0;}\n')

