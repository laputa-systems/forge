# Upstream draft: fix(codegen): stack slots are not shared in functions with more than 512 slots

- Fork branch: `claude/project-thread-jj7o66-slots-cap` at laputa-systems/forge@a70c7054fc56b14f0552e903b2686192d550be8f (one commit cherry-picked onto 0xtlt/forge@9e2ba9060ff6be09ac686a755f630f339b52504b)
- Answers upstream issues: none found; related #189 (slot reuse; its state was not checked)
- Suggested upstream action: issue + pull request from the branch. Posting to 0xtlt/forge needs Joshua's explicit consent for each post.

---

**Title (issue):** fix(codegen): stack slots are not shared in functions with more than 512 slots

On 0xtlt/forge@9e2ba9060ff6be09ac686a755f630f339b52504b, [color_stack_slots](https://github.com/0xtlt/forge/blob/9e2ba9060ff6be09ac686a755f630f339b52504b/crates/forge-codegen/src/stack_slots.rs#L138) does nothing for a function with more than [MAX_SLOTS = 512](https://github.com/0xtlt/forge/blob/9e2ba9060ff6be09ac686a755f630f339b52504b/crates/forge-codegen/src/stack_slots.rs#L63) stack slots, so every slot gets its own region. The reproduction has 640 scopes with one 64-byte array each: its frame is 51,248 bytes, and 112 bytes with the fix. A large `match` reaches this count.

**Environment:** Linux 6.18.44 x86_64 (Intel Xeon @ 2.10GHz, cloud VM), Docker 29.10.1, rustc 1.102.0-nightly (8eb778d04 2026-11-12) = nightly-2026-11-13, Forge built from source in the Dockerfile.

**Reproduction** (Dockerfile in this directory):

```sh
docker build --no-cache .                                                     # 0xtlt/forge@9e2ba9060ff6be09ac686a755f630f339b52504b: fails
docker build --no-cache --build-arg FORGE=laputa-systems/forge/tar.gz/a70c7054fc56b14f0552e903b2686192d550be8f .   # fix: passes
```

On 0xtlt/forge@9e2ba9060ff6be09ac686a755f630f339b52504b:

```
frame of scopes: 51248 bytes
thread 'main' panicked at src/main.rs:36:5:
640 disjoint 64-byte arrays took 51248 bytes of stack
```

With the fix:

```
frame of scopes: 112 bytes
```

**Fix** (pull request body only): The cap is now on the interference matrix (slots × ceil(slots/64) words ≤ 1 << 17, the same bound as the per-block sets), about 2,880 slots, instead of 512 slots. Unit test more_than_five_hundred_slots_still_share colors 900 short-lived slots into one region.

**Tested:** Ran the reproduction against both commits in a cloud Linux x86_64 container with two harness substitutions only (harness-run.sh): a proxy CA layer after FROM, and the codeload tarball served from `git archive` of the same commit, because the cloud proxy refuses codeload. The layer cache was shared across runs. Not yet done: a `docker build --no-cache` run of the Dockerfile exactly as pasted on a machine with direct network, and the project's own `cargo test` on the branch.
