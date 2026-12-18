# Shared helpers for the R2-A store-safety matrix. Source after env.sh. POSIX sh.
# Records go to $REC as one tab separated line: case, key, value.
tgt=x86_64-unknown-linux-musl

rec() { printf '%s\t%s\t%s\n' "$1" "$2" "$3" >>"$REC"; }

now_ms() { awk '{printf "%d", $1 * 1000}' /proc/uptime; }

# fbuild CASE SRC TARGET_DIR STORE [forge flags...]: forge build --release, FORGE_VERBOSE parsed.
# STORE=none adds --no-store. Extra environment comes from the caller (exported).
fbuild() {
  _c=$1 _src=$2 _td=$3 _st=$4; shift 4
  _log="$OUT/$_c.log"
  _t0=$(now_ms)
  if [ "$_st" = none ]; then _ns=--no-store; _stenv=$SCRATCH/fstore-unused; else _ns=; _stenv=$_st; fi
  case " $* " in *" --llvm "*) _nf= ;; *) _nf=--no-llvm-fallback ;; esac
  (cd "$_src" && FORGE_VERBOSE=1 FORGE_STORE=$_stenv CARGO_TARGET_DIR=$_td \
     "$FORGE_BIN" build --release --target $tgt $_nf --no-host-macros $_ns "$@") >"$_log" 2>&1
  _rc=$?
  _t1=$(now_ms)
  rec "$_c" rc "$_rc"
  rec "$_c" wall_ms "$((_t1 - _t0))"
  rec "$_c" units "$(sed -n 's/^forge: *\(hit\|miss\) \([A-Za-z0-9_]*\) .*/\2:\1/p' "$_log" | tr '\n' ' ')"
  rec "$_c" summary "$(rg -o '[0-9]+ units from the store.*|[0-9]+ units? compiled.*' "$_log" | head -1)"
  rec "$_c" warn "$(rg -c 'forge: (warning|error)' "$_log" || true)"
  return 0
}

# fx_sums TARGET_DIR: "name sha256" for every artifact the fixture release build produces.
fx_sums() {
  _d=$1/$tgt/release
  { [ -f "$_d/fx-bin" ] && sha256sum "$_d/fx-bin" | awk '{print "fx-bin",$1}'
    for _f in "$_d"/build/fx-lib/*/out/*.rlib "$_d"/build/fx-lib/*/out/*.rmeta "$_d"/build/fx-lib/*/out/*.forge-lto; do
      [ -f "$_f" ] && printf '%s %s\n' "$(basename "$_f" | sed 's/-[0-9a-f]\{16\}//')" "$(sha256sum "$_f" | cut -d' ' -f1)"
    done
  } 2>/dev/null | sort
}

fx_run() { "$1/$tgt/release/fx-bin" 2>&1 | head -3; }

# same_sums CASE A_DIR B_DIR NAME: records whether the artifact sums match.
same_sums() {
  fx_sums "$2" >"$OUT/.a.sums"; fx_sums "$3" >"$OUT/.b.sums"
  if cmp -s "$OUT/.a.sums" "$OUT/.b.sums"; then rec "$1" "$4" identical
  else rec "$1" "$4" "DIFFER:$(diff "$OUT/.a.sums" "$OUT/.b.sums" | sed -n 's/^[<>] \([^ ]*\) .*/\1/p' | sort -u | tr '\n' ',')"; fi
}

# manifest_out STORE NAME_SUFFIX: blob path of the first manifest output whose name ends with NAME_SUFFIX.
blob_of() {
  rg -N -H --no-heading "^out\t[0-9a-f]+\t[0-9]+\t[0-9]\t.*$2\$" "$1/v2/units" 2>/dev/null | head -1 \
    | awk -F'\t' '{d=$2; printf "%s/v2/blobs/%s/%s\n", "'"$1"'", substr(d,1,2), d}'
}

# flip_byte FILE: invert one byte in the middle.
flip_byte() {
  _fsz=$(stat -c %s "$1"); _foff=$((_fsz / 2))
  _fb=$(od -An -tu1 -j "$_foff" -N 1 "$1" | tr -d ' ')
  _fn=$(( (_fb + 128) % 256 ))
  chmod u+w "$1"
  printf "$(printf '\\%03o' "$_fn")" | dd of="$1" bs=1 seek="$_foff" conv=notrunc 2>/dev/null
}

# copy_store SRC DST: independent copy (no shared inodes with any target).
copy_store() { rm -rf "$2"; cp -R "$1" "$2"; }

store_stat() { echo "units=$(fd -t f . "$1/v2/units" 2>/dev/null | wc -l | tr -d ' ') blobs=$(fd -t f . "$1/v2/blobs" 2>/dev/null | wc -l | tr -d ' ')"; }

# killtree PID: SIGKILL a process and all its descendants (narrow: only this tree).
killtree() {
  _all=$1
  _frontier=$1
  while [ -n "$_frontier" ]; do
    _next=
    for _p in $_frontier; do
      _kids=$(ps -o pid= -o ppid= | awk -v p="$_p" '$2 == p {print $1}')
      _next="$_next $_kids"
    done
    _frontier=$(echo $_next)
    _all="$_all $_frontier"
  done
  # shellcheck disable=SC2086
  kill -9 $_all 2>/dev/null || true
}

# bsnap CASE SRC TARGET STORE [flags]: build into a freshly removed target dir, save artifact sums and run output.
bsnap() {
  _bc=$1 _bs=$2 _bt=$3 _bst=$4; shift 4
  rm -rf "$_bt"
  fbuild "$_bc" "$_bs" "$_bt" "$_bst" "$@"
  fx_sums "$_bt" >"$OUT/$_bc.sums"
  rec "$_bc" run "$(fx_run "$_bt")"
}
# cmp_sums CASE_A CASE_B LABEL: compare the saved sums of two bsnap cases.
cmp_sums() {
  if cmp -s "$OUT/$1.sums" "$OUT/$2.sums"; then rec "$3" "bytes($1 vs $2)" identical
  else rec "$3" "bytes($1 vs $2)" "DIFFER:$(diff "$OUT/$1.sums" "$OUT/$2.sums" | sed -n 's/^[<>] \([^ ]*\) .*/\1/p' | sort -u | tr '\n' ',')"; fi
}
