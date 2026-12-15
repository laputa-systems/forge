# Forge Fork Charter

**Earn the compiler switch. Never make the system wait for it.**

Forge is our proving ground for a faster Rust compiler on fleet workloads. XSH and Play expose real codegen and rebuild costs; Asterinas exercises a different, freestanding contract. The point is better working software, not using Forge everywhere.

- **Own a small fork.** Keep upstream fixes portable and our delta legible. Preserve the trimmed platform floor, XSH ports, and Buildlib's publishing and rustc compatibility contract on refresh. Leave unrelated targets, distribution machinery, and benchmark suites out.
- **Separate compiler claims from cache claims.** Prove the actual backend produced the code without LLVM fallback. Compare results against the pinned reference, then measure clean and warm builds and the resulting programs separately. Solve shared caching with kache without letting a hit stand in for a codegen proof.
- **Keep a reliable exit.** Compiler experiments stay out of the kernel's critical path. Keep LLVM as Asterinas's reference and default unless a separate promotion earns the switch. A fork refresh alone doesn't repin a consumer.

This fork serves the [Fleet Creed](https://github.com/laputa-systems/stuff/blob/main/docs/charter.md). See [AGENTS.md](../AGENTS.md) for the supported floor and rebase rules.
