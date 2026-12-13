"""Use Python wide integers as an independent u256 right-shift oracle."""
import random
import struct
import sys
from pathlib import Path

MASK = (1 << 64) - 1


def limbs(value):
    # Observed Nov 9 memory layout: hi:u128 then lo:u128, both little-endian.
    return ((value >> 128) & MASK, value >> 192, value & MASK, (value >> 64) & MASK)


rng = random.Random(0x5b7b37ae + 256)
values = [0xFEDCBA9876543210_0123456789ABCDEF_D0E1F2F3E4D5C6B7_1020304050607080, 0, 1, (1 << 256) - 1]
values += [1 << (start + bit) for start in (0, 64, 128, 192) for bit in (0, 1, 63)]
values += [rng.getrandbits(256) for _ in range(32)]
with Path(sys.argv[1]).open("xb") as output:
    for value in values:
        for shift in range(256):
            output.write(struct.pack("<9Q", *limbs(value), shift, *limbs(value >> shift)))
