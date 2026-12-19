# Groups `perf script -F ip,sym` lines by region: LLVM and Forge Mcycles per pass and their ratio.
function region(s) {
    if (s ~ /^(memcpy|memmove|memset|memcmp|bcmp|__memcpy_fwd)/) return "libc memory"
    if (s ~ /xsh_allocator::|mi_malloc|mi_free|alloc::raw_vec/) return "allocator"
    if (s ~ /indexed::full::(schema|decode)|decode_row|decode_variant/) return "indexed row decode"
    if (s ~ /drop_glue|drop_slow|core::clone::Clone/) return "clone and drop"
    if (s ~ /lowered_run|eval_indexed|Evaluator|lowered_ops|runtime::eval::indexed/) return "indexed evaluator"
    if (s ~ /deser|json|codec/) return "codec"
    if (s ~ /sema|signature|registry|symbol|parser|lexer|syntax/) return "startup and frontend"
    return "other"
}
BEGIN { scale = period / passes / 1e6; print "region\tllvm_mcycles\tforge_mcycles\tratio" }
NF < 2 { next }
{
    backend = FILENAME
    sub(/.*\./, "", backend)
    $1 = ""
    name = region(substr($0, 2))
    count[name, backend]++
    total[backend]++
    if (!(name in seen)) { seen[name] = 1; order[++names] = name }
}
END {
    for (i = 1; i <= names; i++) {
        llvm = count[order[i], "llvm"]
        forge = count[order[i], "forge"]
        printf "%s\t%.2f\t%.2f\t%s\n", order[i], llvm * scale, forge * scale, llvm ? sprintf("%.3f", forge / llvm) : "-"
    }
    printf "total\t%.2f\t%.2f\t%.3f\n", total["llvm"] * scale, total["forge"] * scale, total["forge"] / total["llvm"]
}
