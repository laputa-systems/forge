"""Derive x-y cases by flipping every y sign in pinned exact x+y cases."""
import hashlib
from pathlib import Path
import sys

source, target = map(Path, sys.argv[1:])
vectors = bytearray(source.read_bytes())
if hashlib.sha256(vectors).hexdigest() != "955071ca53c914c19b089a425038f5178eb9f4da83902adb98b7f94840bb942a":
    raise SystemExit("expected the pinned 108143-case addition corpus")
for offset in range(31, len(vectors), 48):
    vectors[offset] ^= 128
with target.open("xb") as output:
    output.write(vectors)
