# B1 SSD KV tier: preregistration

Frozen at stage approval; changes only by dated amendment.

## Hypotheses and falsifiers
- H-EID: a prompt decoded after restoring its prefix from the SSD tier gives bitwise identical logits (sha256 per step, 1 prefill-final + 16 decode steps) and tokens vs from scratch. Falsified by any differing step.
- H-RESTORE: restore of the 32768-token prefix (2048 blocks + boundary snapshot) takes <= 1/20 of the same-process 32768-token chunked prefill. Metric `ratio` = restore_ms / recompute_ms, minimize, bar 0.05, 3 repeats, every repeat must pass (median reported). Falsified by ratio > 0.05. The ratio uses F_NOCACHE reads; the warm-cache ratio is reported, not gated.
- H-CORRUPT: one flipped byte in a block page file (data region) is rejected by SHA-256 digest, the block (and its suffix) is recomputed, the run completes and its final logits sha256 equals scratch. Falsified by acceptance of the bytes, a failed run, or a differing logits hash.
- H-SUITE: cargo test --release --features "rt-engine rt-mlx" green; store unit tests (`store::`, feature rt-stores) green; native/rt/tests/run_tests.sh "8 passed, 0 failed"; run_mlx_tests.sh PASS. A red suite blocks all other gates and any result produced after it is void.

## Environment
quiet() guard (AC power, load < 3, top process < 50 percent, wait cap 600 s) before and after the timed region; surreal-db SIGSTOP during the restore gate and always SIGCONT. Model Qwen3.6Cyber, MLX executor, page_tokens 16, prefill chunk 2048, Mode::Deterministic.

## Measurement definition
recompute_ms = wall time of 16 Direct prefill steps for LC32k (engine already warm: one untimed 2048-token step first). restore_ms = wall time from calling `restore_prefix` (file open, read, verify, convert, write_page into allocated pages, snapshot write) to completion. Same process, same engine, same quiet window.

## Not claimed
No claim about cold SSD without F_NOCACHE guarantees; no claim for scheduler end-to-end TTFT; pages persist as f32 files (2x pool bytes). Labels: gates = LIVE-MEASURED; unit tests, scheduler Persistence wiring = COMPONENT-TESTED.

## Stop rules
Two cycles without kept gain, or redesign_required: stop and report.

## Dated amendment (2026-11-30, rev 3, before any candidate was submitted)
Pre-registration rev 2 omitted `src/rt/engine.rs`. A development run showed `Engine::read_page/write_page/read_snapshot/write_snapshot` size their buffers as `caps.page_bytes / 4`, which is half the real element count for the bf16 pool, so every page/snapshot copy of a real-weight engine fails with a size mismatch (the existing write-behind path could not have persisted a real-weight engine). The scope now includes `src/rt/engine.rs` (element width derived from the KV slot layout) and `src/rt/store/kv_tier.rs` (`KvTierConfig::from_engine`). The suite gate also failed at baseline in rev 2 because the git-ignored `db/surreal` schema files were missing from this worktree (root-caused, copied from the main checkout read-only; not a code defect). Hypotheses and thresholds are unchanged.

## Scope and gates
Only these paths may be created or modified by implementation work. The owner gates (suite, eid, corrupt, restore) apply as set by the owner; `scripts/frontier/b1_gates.sh` is outside the scope.

```scope
{"allowed_paths": ["src/rt/store/ssd.rs", "src/rt/store/mod.rs", "src/rt/store/disk_blob.rs", "src/rt/store/kv_tier.rs", "src/rt/engine.rs", "examples/rt_b1_gates.rs", "Cargo.toml", "README.md", "docs/RT_B1_SSD_KV_TIER.md", ".gitignore"]}
```
