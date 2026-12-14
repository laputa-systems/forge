---
name: forge-rebase
description: Rebase the Laputa Forge fork onto 0xtlt/forge while preserving fleet toolchain requirements, local fixes, and intentional benchmark trimmings.
---

1. Read the repository root AGENTS.md. Fetch Laputa main and 0xtlt/forge
   main, record both exact SHAs and the merge base. Work on a new review ref
   in a clean worktree and keep the pre-rebase main reachable. Only rebase
   commits on main; do not silently import parked review experiments.
2. Replay the fork with `git rebase --rebase-merges --onto <upstream-sha>
   <merge-base>` from the review ref. For each conflict, check the original
   patch and upstream implementation. Drop a fork fix only after checking
   equivalent behavior and keeping a relevant test. Review `git range-diff`
   and the net tree diff; preserve Buildlib, the fleet pin, musl hosting,
   default guards and no-fallback smoke tests.
3. Read the trimmings in AGENTS.md and audit their entry points, not just
   directories. For Shopify, check `git ls-files benchmarks/shopify-function`
   is empty and search the workflow, harness and fixture dispatch for active
   Shopify references. Confirm no Nix/mise, upstream installers or publishers,
   branding, or scheduled rustc suite returned. Keep the Buildlib publisher
   and manual rustc suite, and do not delete generic compiler tests or fixes.
4. Run benchmark-harness unit tests and workflow/shell checks for harness
   changes. For compiler changes, build the plugin with the exact fleet
   rustc and run target tests plus the freestanding opt-in/refusal smoke.
   Verify a real no-LLVM-fallback XSH build before changing a consumer pin.
   Report which architecture was executed; keep missing platform gates open.
5. Publish the review ref and verify the remote SHA and source tree. Keep
   main untouched until qualification and review. Updating a published main
   with rewritten history requires explicit approval and the verified old-SHA
   lease; otherwise use an approved non-destructive integration.
