import struct
from pathlib import Path
from random import Random
r=Random(0x5b7b37ae)
for width,bias,ebits,frac in ((32,127,8,23),(64,1023,11,52)):
 s,one,inf=1<<(width-1),bias<<frac,((1<<ebits)-1)<<frac
 mask=s-1
 xs=set()
 for x in (0,1,1<<frac,one//2,one- (1<<frac),one,one+(1<<frac),inf,inf|(1<<(frac-1)),mask):
  for d in range(-64,65):
   if 0<=x+d<=mask:
    xs.update((x+d,s|(x+d)))
 for _ in range(24000):
  exp=r.randrange(bias+1)
  x=(exp<<frac)|r.getrandbits(frac)
  xs.update((x,s|x))
 for _ in range(10000):xs.add(r.getrandbits(width))
 fmt='<I' if width==32 else '<Q'
 # First six values are 1,-1,+0,-0,+2,-2 exact/special sentinels.
 first=(one,s|one,0,s,one+(1<<frac),s|(one+(1<<frac)))
 data=(*first,*sorted(xs-set(first)))
 Path(f'inputs-{width}.bin').write_bytes(b''.join(struct.pack(fmt,x) for x in data))
 print(width,len(data))
