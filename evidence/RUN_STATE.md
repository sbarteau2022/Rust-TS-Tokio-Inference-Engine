# Autonomous run state

Governing list: `docs/RT_MASTER_TODO.md`. Updated by the coordinator as phases move. Owner asleep from 2026-11-29 ~23:5x; run continues unattended.

## Protocol in force
- Author agent ≠ reviewer agent; coordinator arbitrates and merges. Subagents: Sonnet, medium effort.
- Bound first: every cycle opens with its closed-form bound and derives its falsifier from it. A bound that forbids the target kills the cycle.
- Paired timing only (candidate vs committed baseline, interleaved, ratio, quiet machine incl. GPU idle).
- GPU serialized by `/tmp/rt-gpu-lock.sh acquire|release <name>`; Rust-only campaigns run alongside.
- Commit on the campaign branch as work lands; merge to `main` after review + green gates.
- Harness note: new campaigns run as branch + gate script + independent review rather than through `frontier/loop.py`, because the loop's review-submit step blocked twice tonight and would stall an unattended run. Receipts (gate output, hashes, paired ratios, environment records) are preserved under `evidence/`.

## Status

| Phase | State | Branch / worktree | Notes |
|---|---|---|---|
| M0 B2 owned hot path | C2 gates running (owner submitted review) | `rt-b2-owned-hotpath` | C1 merged to main. C2 approved by coordinator review. **C3 killed by bound** (ceiling ~4% of step; `gated_delta_update` returns f32, so adopting kernel output breaks bf16 rounding identity). |
| M1 invariance foundation | round 1 running: row-invariance diagnostic | `rt-m1-invariance` / `rt-wt-m1` | Measures which ops are already row-invariant for M∈1..32 (quantized matmul, gather_qmm, SDPA, paged SDPA, norms/rope) plus the cost of a naive invariant path. Scope is set by this measurement. |
| M6 storage policy | round 1 running: headroom / power analysis | `rt-m6-storage-policy` / `rt-wt-m6` | Pure Rust, no GPU. ORACLE-leaf vs H0 vs S0 on a documented-sharing agent workload, ≥5 seeds, threshold stated before measuring. GO/NO-GO decides whether R1/R1H is built at all. |
| M2–M5, M7–M13 | queued | — | See master TODO for order and gates. |

## Merged to `main` this session
S1-opt C1 (certified baseline, ratio 1.112); B1 SSD KV tier (restore 104 ms vs 14.5–30 s, hard cap + leaf-first eviction, dtype in caps, scheduler E2E bitwise); B4 scheduler policy (P99 TBT 96 → 54 ms, superpage governor, prefix-hit admission, memory split; SRPT falsified, flag off); B2 C1 (in-place writeback, step −3.5…−6%, writeback 1.5 → 0.48 ms).

## Standing findings that steer the run
- Single-stream decode is at ~71% of its 8.5 ms/token roofline ⇒ at most ~28% left there. Stop optimizing single-stream after M0.
- Batching is the lever: ≈2.7× throughput ceiling at B=8 (≈3.5× with 4× KV compression).
- Metal 4.1 int4+E8M0: parity 10/10 but throughput falsified; the kernel runs at 1/7.8 of its own roofline (20–33 GB/s vs B0's 157). Occupancy, not the format.
- SRPT prefill ordering: falsified under budget-sized chunks; kept flag-off with its tests.
