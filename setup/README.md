# Fleet Forge setup

Use this composite action in a checked-out Linux x86-64 or arm64 job with
Rustup, jq, a C linker and the native musl runtime available (loader and
musl-linked `libgcc_s.so.1`). Alpine supplies these with its normal C toolchain;
the Ubuntu-hosted compatibility smoke explicitly installs both before invoking
the action. The action does not install OS packages or change the runner's libc. Pin the action by commit and the Forge
archive by exact release in the caller's Buildlib tools lock:

```yaml
- uses: laputa-systems/forge/setup@<reviewed-commit-sha>
  with:
    lock: .github/tools.lock.json
- run: forge build --locked --release
```

The checked-in [.github/tools.lock.json](../.github/tools.lock.json)
uses the same Forge release as XSH. Refresh the caller pin with
`buildlib tools lock forge release-<source-sha>`; do not select a floating
channel or substitute an upstream archive. Buildlib installs and records
the locked executable. The action obtains the release nightly from
[sources.lock.json](../sources.lock.json) and checks the full
[rustc commit](rustc.commit) and musl host triple before exporting the
binary, plugin, and exact Rust toolchain to subsequent steps. It does not
change the runner's Rustup default: the job uses a private Rustup home.
Consumers needing additional Rust components or
target libraries should install them for the returned toolchain explicitly.

The action tests a fresh offline release build using the packaged plugin
and no LLVM fallback, then runs the executable. Only then does it set
`FORGE_BACKEND`, `FORGE_RUSTC`, `FORGE_CARGO`, `RUSTUP_TOOLCHAIN` and
`FORGE_NO_LLVM_FALLBACK=1`. Do not override them with a different compiler or
backend in jobs qualifying Forge. Forge-specific compilation caching is
separate; keep using the existing Buildlib restore/save pair if needed.

The dated **release** toolchain is separate from the fork's upstream source
compatibility jobs in `ci.yml`. This setup does not change those jobs, publish
an archive, or qualify a cross target or macOS. The release builder checks
the same compiler fingerprint before packaging. For older releases, ignore
the source-compatible nightly shown in `forge --forge-version`; use the
setup receipt as the installed release's toolchain identity. The Linux hosted smoke tests
installation and code generation with the pinned musl toolchain and host
loader; it is not a claim that the underlying hosted runner is musl-only.
