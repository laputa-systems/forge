# Upstream drafts for 0xtlt/forge

Drafted with joshuarli/usr's bug-report skill. Nothing here has been posted upstream:
each post to 0xtlt/forge needs Joshua's explicit consent for that post.
laputa-systems/forge has issues turned off, so the drafts live here instead of in
"Upstream draft:" issues. Once issues are on, file each draft.md as an issue titled
"Upstream draft: <title>" with the label upstream-draft (the label exists).

All branches are one cherry-pick onto 0xtlt/forge@9e2ba9060ff6be09ac686a755f630f339b52504b.

| Dir | Branch | Upstream | Repro on base / fix |
|---|---|---|---|
| xar | claude/project-thread-jj7o66-xar | #1264 | fails / passes |
| labels | claude/project-thread-jj7o66-asm-labels | none found | fails / passes |
| sections | claude/project-thread-jj7o66-asm-sections | none found | fails / passes |
| slotcap | claude/project-thread-jj7o66-slots-cap | none found (#189 related) | 51,248 B / 112 B |
| escape | claude/project-thread-jj7o66-slots-escape (8a99688d2dbf7ef6bc79563bb4c68ce0e6e70dd6) | #189 related | NO REPRO YET: escape/Dockerfile passes on base too (4,168 B both). Needs a program where a slot merged through a select/block param, or passed to drop glue / a nocapture call, keeps a big frame on base. A select test (two 2 KiB arrays x 8 scopes) gave 16,496 B on both base and fix. |
| muslhost | claude/project-thread-jj7o66-musl-host (0897b7403341e38efa77b77b5dd5c4be949969ed) | none found | NOT RUN: muslhost/Dockerfile (Alpine 3.24) written, never built. Upstream HOST_TARGET falls back to aarch64-apple-darwin on musl hosts (crates/forge-tool/src/wrapper.rs). Title idea: fix(host): forge built on a musl linux host cannot use its plugin. |

harness-run.sh is how the cloud runs were made (proxy CA + git-archive substitution);
it is not part of any draft. Before posting a draft, run its Dockerfile exactly as
pasted with docker build --no-cache from an empty directory, base and fix, and run
cargo test for the touched crate on the branch.
