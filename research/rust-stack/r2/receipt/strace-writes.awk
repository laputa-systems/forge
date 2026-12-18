# Reduce an strace -f log to the filesystem mutations and reads of every process.
# Output (tab separated): kind, exe, op, path[, path2]
#   kind W = created/written/renamed/removed, R = read-only open that succeeded.
# Usage: awk -f strace-writes.awk -v roots='NAME=/abs/dir;NAME=/abs/dir' LOG
# Roots longest-first are replaced by $NAME, 16-hex hashes by <h>.
function base(p,  n, a) { n = split(p, a, "/"); return a[n] }
function norm(p,  i, k, v, kv, nr) {
  for (i = 1; i <= nroots; i++) { if (index(p, rootdir[i]) == 1) { p = "$" rootname[i] substr(p, length(rootdir[i]) + 1); break } }
  gsub(/[0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]/, "<h>", p)
  gsub(/rcw\.[A-Za-z0-9]+/, "rcw.<r>", p)
  return p
}
function quoted(s, n,   i, out, rest) {
  # n-th double-quoted string of s (no escapes handled beyond \")
  rest = s
  for (i = 1; i <= n; i++) {
    if (!match(rest, /"([^"\\]|\\.)*"/)) return ""
    out = substr(rest, RSTART + 1, RLENGTH - 2)
    rest = substr(rest, RSTART + RLENGTH)
  }
  return out
}
function handle(pid, call, line,   ret, name, p1, p2, flags, e) {
  name = call
  ret = line
  if (!match(ret, / = (-?[0-9]+|\?)[^=]*$/)) return
  ret = substr(ret, RSTART + 3)
  sub(/[ ].*/, "", ret)
  if (name ~ /^(clone|clone3|fork|vfork)$/) { if (ret + 0 > 0) exe[ret] = exe[pid]; return }
  if (name == "execve") { if (ret == "0") { exe[pid] = base(quoted(line, 1)) ; ex = quoted(line,1) } return }
  if (ret ~ /^-/) return
  e = (pid in exe) ? exe[pid] : "?"
  if (name == "openat" || name == "open" || name == "creat") {
    p1 = quoted(line, 1)
    if (name == "creat") { print "W\t" e "\tcreat\t" norm(p1); return }
    flags = line
    if (flags ~ /O_(WRONLY|RDWR|CREAT|TRUNC)/) print "W\t" e "\topen-w\t" norm(p1)
    else if (p1 != "" && p1 !~ /^\/(proc|dev|sys)\//) print "R\t" e "\topen-r\t" norm(p1)
  } else if (name ~ /^rename(at2?)?$/) {
    print "W\t" e "\trename\t" norm(quoted(line, 1)) "\t" norm(quoted(line, 2))
  } else if (name ~ /^(unlink|unlinkat|rmdir)$/) {
    print "W\t" e "\tunlink\t" norm(quoted(line, 1))
  } else if (name ~ /^(link|linkat)$/) {
    print "W\t" e "\tlink\t" norm(quoted(line, 1)) "\t" norm(quoted(line, 2))
  } else if (name ~ /^symlink(at)?$/) {
    print "W\t" e "\tsymlink\t" norm(quoted(line, 1)) "\t" norm(quoted(line, 2))
  } else if (name ~ /^mkdir(at)?$/) {
    print "W\t" e "\tmkdir\t" norm(quoted(line, 1))
  } else if (name ~ /^(truncate)$/) {
    print "W\t" e "\ttruncate\t" norm(quoted(line, 1))
  }
}
BEGIN {
  n = split(roots, rs, ";"); nroots = 0
  for (i = 1; i <= n; i++) { split(rs[i], kv, "="); if (kv[1] != "") { nroots++; rootname[nroots] = kv[1]; rootdir[nroots] = kv[2] } }
  # longest root first
  for (i = 1; i <= nroots; i++) for (j = i + 1; j <= nroots; j++) if (length(rootdir[j]) > length(rootdir[i])) {
    t = rootdir[i]; rootdir[i] = rootdir[j]; rootdir[j] = t; t = rootname[i]; rootname[i] = rootname[j]; rootname[j] = t }
}
{
  pid = $1
  rest = $0; sub(/^[0-9]+ +/, "", rest)
  if (rest ~ /^<\.\.\. [a-z0-9_]+ resumed>/) {
    call = rest; sub(/^<\.\.\. /, "", call); sub(/ resumed>.*/, "", call)
    tail = rest; sub(/^<\.\.\. [a-z0-9_]+ resumed>/, "", tail)
    full = pend[pid] tail; delete pend[pid]
    handle(pid, call, full)
  } else if (rest ~ /<unfinished \.\.\.>$/) {
    pre = rest; sub(/ ?<unfinished \.\.\.>$/, "", pre)
    pend[pid] = pre
  } else if (match(rest, /^[a-z0-9_]+\(/)) {
    call = substr(rest, 1, RLENGTH - 1)
    handle(pid, call, rest)
  }
}
