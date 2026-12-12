# Upstream draft: fix(x86-64): asm! is refused in place when the assembler writes DWARF for it

- Fork branch: `claude/project-thread-jj7o66-asm-sections` at laputa-systems/forge@42a6cc20bddc7e6f9c439bddb92816c5da266ae5 (one commit cherry-picked onto 0xtlt/forge@9e2ba9060ff6be09ac686a755f630f339b52504b)
- Answers upstream issues: none found; background #193 / PR #236 (in-place asm!)
- Suggested upstream action: issue + pull request from the branch. Posting to 0xtlt/forge needs Joshua's explicit consent for each post.

---

**Title (issue):** fix(x86-64): asm! is refused in place when the assembler writes DWARF for it

On 0xtlt/forge@9e2ba9060ff6be09ac686a755f630f339b52504b, [extract](https://github.com/0xtlt/forge/blob/9e2ba9060ff6be09ac686a755f630f339b52504b/crates/rustc_codegen_forge/src/asm_x86_inline.rs#L112) refuses an assembled template whose object has any non-empty section of kind `Other` ([line 121](https://github.com/0xtlt/forge/blob/9e2ba9060ff6be09ac686a755f630f339b52504b/crates/rustc_codegen_forge/src/asm_x86_inline.rs#L121)). An assembler that writes DWARF for the .s file (`cc -g`, and `zig cc` always) adds .debug_* sections, so every template looks like it emits data. A template that reads rsp then fails a strict build. The reproduction sets `CC` to `cc -g`.

**Environment:** Linux 6.18.44 x86_64 (Intel Xeon @ 2.10GHz, cloud VM), Docker 29.10.1, rustc 1.102.0-nightly (8eb778d04 2026-11-12) = nightly-2026-11-13, Forge built from source in the Dockerfile.

**Reproduction** (Dockerfile in this directory):

```sh
docker build --no-cache .                                                     # 0xtlt/forge@9e2ba9060ff6be09ac686a755f630f339b52504b: fails
docker build --no-cache --build-arg FORGE=laputa-systems/forge/tar.gz/42a6cc20bddc7e6f9c439bddb92816c5da266ae5 .   # fix: passes
```

On 0xtlt/forge@9e2ba9060ff6be09ac686a755f630f339b52504b:

```
error: rustc_codegen_forge cannot emit this `asm!` in place (the template emits data or a second section), and it reads rsp, rbp or a rip-relative address that a wrapper function would change
```

With the fix:

```
    Finished `release` profile [optimized] target(s) in 0.19s
(the program then runs and its assert passes)
```

**Fix** (pull request body only): `extract` skips ELF sections without SHF_ALLOC: the program never loads them, so they cannot change the code placed in line. A unit test builds an object with a .debug_info section and a relocation against .text and checks that the code is kept and the debug section dropped, and that a loaded data section is still refused.

**Tested:** Ran the reproduction against both commits in a cloud Linux x86_64 container with two harness substitutions only (harness-run.sh): a proxy CA layer after FROM, and the codeload tarball served from `git archive` of the same commit, because the cloud proxy refuses codeload. The layer cache was shared across runs. Not yet done: a `docker build --no-cache` run of the Dockerfile exactly as pasted on a machine with direct network, and the project's own `cargo test` on the branch.
