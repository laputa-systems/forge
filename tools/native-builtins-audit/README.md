# Native compiler-builtins archive audit spike

Standalone and unwired. Does not admit compiler-builtins or change Forge's
compiler-builtins guard. Internal closure for the explicitly supplied roots
only; no claim about full build-std or the final linked provider.

Run `cargo build --manifest-path tools/native-builtins-audit/Cargo.toml`,
then `sh tools/native-builtins-audit/smoke.sh tools/native-builtins-audit/target/debug/forge-native-audit`.
Use GNU as/ar on x86-64 for the synthetic suite. Inspect a concrete artifact
with `forge-native-audit path/to/libcompiler_builtins.rlib ROOT...`. Supply
all helper names from the pinned all-CGU audit, not a passing subset.

The checker expects ordinary x86-64 ELF relocatable objects, strict sized
function bounds, a symbol index, and no COMDAT. It decodes control flow from
root entries, follows relocations *and* locally resolved direct branches,
checks ambiguous weak providers, and collapses co-addressed aliases by member,
section and entry offset. Unknown control flow and link transformations
refuse. It does not analyze data semantics or hostile handwritten assembly.
An unconditional jump to the source entry is conservatively treated as a
cycle and may refuse an ordinary infinite loop. A passing report does not
prove which library a later linker will choose, especially for weak helpers.

A later production gate belongs in a scoped rustc ArchiveBuilder wrapper:
write the actual final rlib into a private sibling temp directory, audit
there, publish by atomic rename only on success (no default/guard change in
this spike). Require explicit root provenance from the actual generated
calls and verify final link provenance independently. Disable incremental,
cache reuse, LTO/deferred objects and opaque nested/assembly members until
proven sound. A final link with external competing providers or transforms
requires revalidation, not reliance on this archive-only result.
