import random
import struct

F = (1 << 112)-1
S = 1 << 127
INF = 32767 << 112
Q = 1 << 111
lo = (1 << 64)-1

def exact(x):
    a=x&(S-1)
    e=a>>112
    return ((a&F) | ((1<<112) if e else 0)) << max(e-1,0)

def expected(a,b):
    aa=a&(S-1)
    bb=b&(S-1)
    if aa>INF: return a|Q
    if bb>INF: return b|Q
    if aa==INF: return INF|Q if (a^b)==S else a
    if bb==INF: return b
    v=(-exact(a) if a&S else exact(a))+(-exact(b) if b&S else exact(b))
    if v==0: return S if a==S and b==S else 0
    s=S if v<0 else 0
    m=abs(v)
    top=m.bit_length()-1
    if top<112: return s|m
    k=top-112
    n,d=divmod(m,1<<k)
    if k:
        half=1<<(k-1)
        if d>half or (d==half and n&1): n+=1
    if n==1<<113:
        top+=1
        n>>=1
    e=top-111
    return s|INF if e>=32767 else s|(e<<112)|(n&F)

small=(1<<112)
one=16383<<112
maxf=INF-1
edge=[0,1,2,3,small-2,small-1,small,small+1,one-1,one,one+1,one+2,
      (16384<<112),maxf-1,maxf,INF,INF|1,INF|(1<<60),INF|Q,INF|Q|0x123456789]
edge+=[S|x for x in edge]
out=open('vectors.bin','wb')
counts={}

def take(label,a,b):
    want=expected(a,b)
    out.write(struct.pack('<6Q',a&lo,a>>64,b&lo,b>>64,want&lo,want>>64))
    counts[label]=counts.get(label,0)+1

for a in edge:
    for b in edge: take('edges',a,b)
for e in range(32767):
    a=(e<<112)|(e&3)
    take('exact_cancel_all_exponents',a,a^S)
    if e>=2:
        half=(1<<(e-2)) if e<=113 else ((e-113)<<112)
        take('ties_all_eligible_exponents',a,half)
        take('ties_all_eligible_exponents',(a^1)|S,half|S)
for e in [2,3,113,114,1000,16381,16383,16384,32766]:
    a=(e<<112)|F
    half=(1<<(e-2)) if e<=113 else ((e-113)<<112)
    for d in [-1,0,1]:
        h=half+d
        for s in [0,S]: take('carry_overflow_below_tie_above',(a|s),(h|s))
rng=random.Random(0x5b7b37ae)
for _ in range(4096):
    a,b=rng.getrandbits(128),rng.getrandbits(128)
    take('arbitrary_bits',a,b)
for _ in range(4096):
    e=rng.randrange(32767)
    f=max(0,min(32766,e+rng.randrange(-125,126)))
    a=(e<<112)|rng.getrandbits(112)|(rng.getrandbits(1)<<127)
    b=(f<<112)|rng.getrandbits(112)|(rng.getrandbits(1)<<127)
    take('adjacent_exponents',a,b)
out.close()
for k,n in counts.items(): print(k,n)
print('total',sum(counts.values()))
