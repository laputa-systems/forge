# LLD emits one file:(section) entry for each live input section.
function reject(input) {
    print "unexpected Crabc link input: " input > "/dev/stderr"
    failed = 1
}
/:\(/ {
    input = $5
    if (!sub(/:\(.*/, "", input)) {
        reject($0)
        next
    }
    if (input == "<internal>" || seen[input]++) next
    if (index(input, lib "/") == 1) {
        name = substr(input, length(lib) + 2)
        if (name ~ /^(rcrt1|crti|crtn)\.o$/) crt[name] = 1
        else if (profile == "crabc-unwind" && name == "libcrabc-unwind.a(crabc-unwind.o)") provider = 1
        else if (name ~ /^libc\.a\(c\.crabc_allocator-[a-f0-9]+\.crabc_allocator\.[a-f0-9]+-cgu\.[0-9]+\.rcgu\.o\.rcgu\.o\)$/) allocator = 1
        else if (name == "libc.a(mimalloc-v3.5.0-static.o)") allocator = 1
        else if (name ~ /^libc\.a\(c\.(c|crabc_core-[a-f0-9]+\.crabc_core|core-[a-f0-9]+\.core)\.[a-f0-9]+-cgu\.[0-9]+\.rcgu\.o(\.rcgu\.o)?\)$/) libc = 1
        else reject(input)
    } else if (index(input, deps "/") == 1) {
        name = substr(input, length(deps) + 2)
        if (name !~ /^lib[a-z0-9_]+-[a-f0-9]+\.rlib\([^()]+\.rcgu\.o\)$/) reject(input)
        else if (name ~ /^lib(panic_unwind|unwind)-/ && profile != "crabc-unwind") reject(input)
        else if (name ~ /^libpanic_unwind-/) runtime = 1
        else if (name ~ /^libstd-/) std = 1
    } else if (index(input, out "/") == 1 && substr(input, length(out) + 2) ~ /^probe\.[a-z0-9.-]+\.rcgu\.o$/) {
        probe = 1
    } else reject(input)
}
END {
    if (profile == "crabc-unwind" && (!provider || !runtime)) reject("missing owned unwind runtime")
    if (!crt["rcrt1.o"] || !crt["crti.o"] || !crt["crtn.o"] || !allocator || !libc || !probe || !std) reject("incomplete static PIE map")
    exit failed
}
