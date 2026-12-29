# GNU-style output from the toolchain's llvm-readobj.
BEGIN {
    arm = target == "aarch64-unknown-linux-musl"
    relative = arm ? "R_AARCH64_RELATIVE" : "R_X86_64_RELATIVE"
}
/INTERP|NEEDED|TEXTREL/ { bad = 1 }
/_Unwind_/ && profile != "crabc-unwind" { bad = 1 }
$1 == "Machine:" { machine = arm ? $2 == "AArch64" : $NF == "X86-64" }
$1 == "Type:" && $2 == "DYN" { dyn = 1 }
$1 == "GNU_STACK" && $(NF-1) == "RW" { stack = 1 }
$1 == "GNU_RELRO" { relro = 1 }
$2 == "(FLAGS_1)" && /NOW/ && /PIE/ { pie = 1 }
$1 == "Relocation" && $2 == "section" {
    if ($3 != "'.rela.dyn'") bad = 1
    expected += $8
}
$3 ~ /^R_/ {
    if ($3 != relative) bad = 1
    relocations++
}
$1 == "Symbol" && $2 == "table" {
    static = $3 == "'.symtab'"
    if ($3 == "'.dynsym'") empty = $5 == 1
}
# On x86-64 the linker relaxes TLS calls but keeps the callee's name. A call that remained would fail --no-undefined.
$7 == "UND" && $1 != "0:" && !(!arm && static && $5 == "GLOBAL" && $8 == "__tls_get_addr") && !($5 == "WEAK" && ($8 == "__cxa_thread_atexit_impl" || $8 == "gettid")) { bad = 1 }
END {
    if (bad || !machine || !dyn || !stack || !relro || !pie || !empty || !relocations || relocations != expected) {
        print "expected a static PIE with relative relocations and no imports" > "/dev/stderr"
        exit 1
    }
}
