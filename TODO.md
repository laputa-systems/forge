Prefix: FRG
Next: 3

### FRG-2 · P2 · A Forge store build's whole-program executable differs from a --no-store build of the same inputs

- **Area:** store, whole-program mode (lto.rs), reproducibility
- **Where:** `crates/rustc_codegen_forge/src/lto.rs` (whole-program cache, `cache_root`/`prefetch`) and the store path in `crates/forge-tool`
- **Problem:** With `release-f69f189183dca49437143aad9144c8ffb0cbc62e` (rustc nightly-2026-11-09, x86_64-unknown-linux-musl), XSH's release-shaped `dist` build (`-Z build-std=std`, `lto = "fat"`, `--no-llvm-fallback`, the crabc owned linker) gives two different executables depending only on the store. `--no-store` gives `xsh` sha256 `284d318c9049a133…` twice, from different target directories and `FORGE_HOME`s. With a store, starting from an empty store and fresh `FORGE_HOME`, it gives `98412d8dd107d1e1…`. A warm rebuild from that store (253 of 254 units hit) and one with a relocated product directory give the same store-mode result. All 202 library `.forge-lto` sidecars are byte-identical between the modes, so the difference comes from the executable's whole-program step. The two binaries are the same size and differ in 35 bytes: 20 in `.note.gnu.build-id`, and 15 in one `.text` function at file offset 15428744, where stack-slot displacements differ (`mov [rsp+0x60]`/`[rbp-0x68]` versus `[rsp+0x68]`/`[rbp-0x60]`). Both binaries pass XSH's startup and SQLite smoke rows. A build served from a shared store therefore cannot be compared byte-for-byte with a clean `--no-store` qualification build. Found by crabc's N0 cache-identity check.
- **Sequencing:** The [Crabc/XSH/Asterinas guest comparison](https://github.com/joshuarli/crabc/blob/main/docs/roadmap.md#joint-guest-qualification) uses one clean `--no-store` XSH artifact by digest on both kernels; do not block that comparison on FRG-2. Before sharing store-mode qualification evidence, close this issue and prove that changed owned inputs invalidate the cached link. Keep the full Forge kernel sysroot gate separate from userspace qualification.
- **Recommendation:** Find what the store mode changes for the linking crate's whole-program step. Candidates are the whole-program cache (`cache_root`) and `lto::prefetch`, for example a module that round-trips through the cache, compared with the in-memory path that `--no-store` takes. Make the output independent of it. Acceptance: a regression test builds one whole-program executable with and without a store, from both a cold and a warm store, and requires byte-identical output.
- **Fix with:** root-cause
- **Effort:** M

