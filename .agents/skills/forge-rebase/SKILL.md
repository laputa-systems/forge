---
name: forge-rebase
description: Refresh Laputa Forge from upstream without restoring intentionally trimmed targets or tooling.
---

1. Read AGENTS.md. Fetch both main refs; record their exact tip and merge base.
   Start from current Laputa main in a clean review worktree. Check again
   before publishing; do not force-push main.
2. Inspect the upstream range by change, then carry compatible fixes forward
   with upstream SHAs recorded. For a full rebase candidate, review
   `git range-diff` and the net diff against current Laputa main before
   publishing. If the upstream replay and the floor conflict, port only the
   relevant code and tests on a fresh branch. Do not mark omitted commits as
   integrated by grafting the whole upstream tip onto the fork.
3. Keep deliberate deletions deleted and audit their entry points, not just
   filenames. Preserve Buildlib, the rustc pin, XSH tooling, and tests that
   cover retained configurations. Identify deferred mixed-target patches.
4. Check compiler changes with pinned rustc, the relevant targeted suite
   and a real consumer with target LLVM fallback off. Where touched, check
   both freestanding opt-in and default refusal. Keep unrun required target
   gates open. Verify exact pushed SHA and review tree.
