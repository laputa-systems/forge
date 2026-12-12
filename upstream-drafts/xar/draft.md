# Upstream draft: fix(aarch64): vxarq_u64 (llvm.aarch64.crypto.xar) is not supported

- Fork branch: `claude/project-thread-jj7o66-xar` at laputa-systems/forge@b36af693e12abe2dd87263cf109e9f8ce0dd84c2 (one commit cherry-picked onto 0xtlt/forge@9e2ba9060ff6be09ac686a755f630f339b52504b)
- Answers upstream issues: closes #1264 (same defect; this adds a fix)
- Suggested upstream action: issue + pull request from the branch. Posting to 0xtlt/forge needs Joshua's explicit consent for each post.

---

**Title (issue):** fix(aarch64): vxarq_u64 (llvm.aarch64.crypto.xar) is not supported

Same defect as #1264; this adds a minimal reproduction and a fix. On 0xtlt/forge@9e2ba9060ff6be09ac686a755f630f339b52504b, a call of `core::arch::aarch64::vxarq_u64` stops at [crates/rustc_codegen_forge/src/simd.rs:5101](https://github.com/0xtlt/forge/blob/9e2ba9060ff6be09ac686a755f630f339b52504b/crates/rustc_codegen_forge/src/simd.rs#L5101), because [try_native_a64](https://github.com/0xtlt/forge/blob/9e2ba9060ff6be09ac686a755f630f339b52504b/crates/rustc_codegen_forge/src/simd.rs#L5111) has no case for `xar`. A strict build fails, and a default build compiles the crate with LLVM. The keccak crate's aarch64 backend calls it.

**Environment:** Linux 6.18.44 x86_64 (Intel Xeon @ 2.10GHz, cloud VM), Docker 29.10.1, rustc 1.102.0-nightly (8eb778d04 2026-11-12) = nightly-2026-11-13, Forge built from source in the Dockerfile.

**Reproduction** (Dockerfile in this directory):

```sh
docker build --no-cache .                                                     # 0xtlt/forge@9e2ba9060ff6be09ac686a755f630f339b52504b: fails
docker build --no-cache --build-arg FORGE=laputa-systems/forge/tar.gz/b36af693e12abe2dd87263cf109e9f8ce0dd84c2 .   # fix: passes
```

On 0xtlt/forge@9e2ba9060ff6be09ac686a755f630f339b52504b:

```
error: LLVM intrinsic `llvm.aarch64.crypto.xar` is not supported by rustc_codegen_forge yet
...
forge: error: the Forge backend cannot compile `t` yet (LLVM intrinsic `llvm.aarch64.crypto.xar` is not supported by rustc_codegen_forge yet): LLVM would compile it, and --no-llvm-fallback forbids that (drop the option to allow LLVM)
```

With the fix:

```
    Finished `release` profile [optimized] target(s) in 0.09s
forge: 0 units from the store, 1 compiled (0 added to the store)
```

**Fix** (pull request body only): `try_native_a64` lowers `xar` to one `xar vd.2d, vn.2d, vm.2d, #imm6` through the raw-instruction call, with the constant rotation in the encoding (`xar_word`, unit-tested against the assembler encoding). tests/rust/aarch64_ext.rs runs xar at rotations 0, 1, 20 and 63; in the fork its output matched LLVM at -O0 and -O2 under qemu-aarch64.

**Tested:** Ran the reproduction against both commits in a cloud Linux x86_64 container with two harness substitutions only (harness-run.sh): a proxy CA layer after FROM, and the codeload tarball served from `git archive` of the same commit, because the cloud proxy refuses codeload. The layer cache was shared across runs. Not yet done: a `docker build --no-cache` run of the Dockerfile exactly as pasted on a machine with direct network, and the project's own `cargo test` on the branch.
