FILENAME == "providers" { provider[$1] = 1; next }
FILENAME == "symbols" {
    if ($3 in provider) {
        if ($3 in live) {
            print "duplicate linked provider", $3
            failed = 1
        }
        live[$3] = $1
    }
    next
}
$5 ~ /:\(/ { owner = $5; next }
$5 ~ /^\./ { owner = ""; next }
NF == 5 && $5 in live {
    seen[$5]++
    if (index(owner, archive "(") != 1 || owner !~ /\.o\):\(/ || ("x" $1) != ("x" live[$5]) || seen[$5] != 1) {
        print "unexpected provider", $5, owner
        failed = 1
    }
}
END {
    if (!("__multf3" in live)) {
        print "missing fixture provider __multf3"
        failed = 1
    }
    for (name in live) {
        if (!seen[name]) {
            print "unverified provider", name
            failed = 1
        }
    }
    exit failed
}
