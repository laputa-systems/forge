# ptamper-kache.sh MODE SUFFIX: flip a byte in / delete the store blob of the stored file whose name ends with SUFFIX
for m in $(fd -H -t f meta.json "$PS/cache/store"); do
  h=$(jaq -r --arg s "$2" '.files[]|select(.name|endswith($s))|.hash' "$m" | head -1)
  [ -n "$h" ] && break
done
[ -n "$h" ] || { echo "no stored file $2" >&2; exit 1; }
f=$PS/cache/store/blobs/$(echo "$h" | cut -c1-2)/$h
[ -f "$f" ] || { echo "no blob $f" >&2; exit 1; }
case $1 in
 delete) rm -f "$f" ;;
 flip) sz=$(stat -c %s "$f"); off=$((sz / 2)); b=$(od -An -tu1 -j "$off" -N 1 "$f" | tr -d ' '); n=$(( (b + 128) % 256 ))
   chmod u+w "$f"; printf "$(printf '\\%03o' "$n")" | dd of="$f" bs=1 seek="$off" conv=notrunc 2>/dev/null ;;
esac
echo "$1 blob $h ($(stat -c %s "$f" 2>/dev/null || echo gone) B)"
