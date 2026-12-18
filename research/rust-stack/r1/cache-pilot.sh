#!/bin/bash
# Only isolated prebuilt cache; no init/profile/host settings.
set -euo pipefail
w=$1; records=$2
b=$(cd -- "$(dirname -- "$0")" && pwd -P)
p="$w/cache-pilot"
mkdir -p "$p/bin"
release=release-8a8422d559a4fa2ddbcd73ac3dff31961c235b4b
for bin in kache kache-engine; do
  name="$bin-x86_64-unknown-linux-musl-static.tar.xz"
  if [ ! -s "$p/$name" ]; then
    curl -fL -sS --retry 1 --max-time 90 "https://github.com/joshuarli/kache/releases/download/$release/$name" -o "$p/$name"
  fi
  if [[ "$bin" == kache ]]; then
    digest=072fab042d6ad25865d7110939fb4ba34e68cb037bdd73db770230348987f6ca
  else
    digest=55624859d2210a371dfea8c75987a1f783f20f51e0e8948d533ae21c4961681d
  fi
  printf '%s  %s\n' "$digest" "$p/$name" | sha256sum -c -
  python3 -B - "$p/$name" "$p/bin/$bin" <<'PY'
from pathlib import Path
import shutil
import sys
import tarfile
dest=Path(sys.argv[2])
with tarfile.open(sys.argv[1]) as archive:
    found=[m for m in archive.getmembers() if m.name==dest.name+"-x86_64-unknown-linux-musl-static"]
    assert len(found)==1 and found[0].isfile()
    with dest.open("xb") as out:
        shutil.copyfileobj(archive.extractfile(found[0]),out)
dest.chmod(0o755)
PY
done
taskset -c 0-3 python3 -B "$b/cache-pilot.py" "$w" "$p" "$records"
