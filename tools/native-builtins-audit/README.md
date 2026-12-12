# Standalone native helper archive audit

This diagnostic does not run from rustc and cannot admit a sysroot. It checks
an explicit array of x86-64 ELF function roots in an archive whose symbol
index agrees with its unique providers. Unknown instructions/control flows,
ambiguous definitions, unsupported relocation forms and cycles refuse.

`cargo build --locked`; `sh smoke.sh target/debug/forge-native-audit`.
Controls include local and weak aliases, a cross-member cycle, self-tail
cycle, ambiguous weak providers, unresolved indirect flow, an exact
non-relaxing RIP-memory GOTPCREL call/tail pair, and refusal of both a relaxed
GOTPCRELX input and a displaced GOT slot. The archive itself is read-only.

The Nov 9 musl control passed 18 helper roots and 24 reachable native
functions in the pinned LLVM-built guest `compiler_builtins` archive,
SHA-256 `0846208dbcb73062d5a47114af46a54734e74fedca78f608459d0604fcbd2036`.
Archive-internal reachability alone does not prove final ELF symbol selection
or validate any Forge-built sysroot. The production recursion guard remains.

An opt-in pinned Nov 9 probe,
`forge-native-audit ARCHIVE --pinned-nov9-probestack ROOT...`, requires
the exact standalone x86-64 stack-probe body and unwind record in one
indexed member. It rejects other definitions, extra allocated sections,
text relocations, and an unwind relocation to the wrong section.
Run `sh probestack-smoke.sh target/debug/forge-native-audit` with the
pinned rustc, GNU as/ar, and rust-src. The fixture assembles the pinned
source without taking native code from an LLVM archive. Ordinary audit
mode and compiler admission are unchanged; this does not qualify a
Forge-built runtime or a final linker provider.
