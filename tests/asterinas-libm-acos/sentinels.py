from pathlib import Path
from struct import unpack
import sys

w = int(sys.argv[1])
b = Path(f"outputs-{w}.bin").read_bytes()
assert len(b) == 60068 * w // 8
got = unpack("<6I" if w == 32 else "<6Q", b[:6 * w // 8])
pi, half = (0x40490FDB, 0x3FC90FDB) if w == 32 else (0x400921FB54442D18, 0x3FF921FB54442D18)
# Stock acosf is one ULP below the correctly rounded constant for these
# squarely valid inputs. Do not accidentally test a host's different libm.
assert got[0] == 0 and abs(got[1] - pi) <= 1 and got[2] == got[3] and abs(got[2] - half) <= 1
inf = 0x7F800000 if w == 32 else 0x7FF0000000000000
assert all(x & ((1 << (w - 1)) - 1) > inf for x in got[4:])
