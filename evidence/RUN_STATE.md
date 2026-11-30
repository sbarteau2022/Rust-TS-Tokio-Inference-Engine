# Autonomous run state

Governing list: `docs/RT_MASTER_TODO.md`. Updated by the coordinator as phases move. Owner asleep from 2026-11-29 ~23:5x; run continues unattended.

## Protocol in force
- Author agent ≠ reviewer agent; coordinator arbitrates and merges. Subagents: Sonnet, medium effort.
- Bound first: every cycle opens with its closed-form bound and derives its falsifier from it. A bound that forbids the target kills the cycle.
- Paired timing only (candidate vs committed baseline, interleaved, ratio, quiet machine incl. GPU idle).
- GPU serialized by `/tmp/rt-gpu-lock.sh acquire|release <name>`; Rust-only campaigns run alongside.
- Commit on the campaign branch as work lands; merge to `main` after review + green suite.
- New campaigns run as branch + gate script + independent review rather than through `frontier/loop.py`: the loop's review-submit step blocked twice and would stall an unattended run. Receipts (gate output, hashes, paired ratios, environment records) are preserved under `evidence/`.
- A preregistered rule that is not met is published as-is. Fixing a provably wrong measuring instrument is allowed only by a fresh preregistration committed **before** the next measurement; the old verdict is never edited.

## Status

| Phase | State | Branch | Notes |
|---|---|---|---|
| M0 B2 owned hot path | **closed, merged** | `rt-b2-owned-hotpath` | C1 in-place writeback; C2 graph nodes 2,973 to 2,213 (-25.6%), paired step_ratio **0.9845**, bitwise. **C3 killed by bound.** |
| M1 invariance | round 1 merged; **cycle 1 running** | `rt-m1-invariance` | Diagnostic settled the scope. Cycle 1 builds the two row-sharing kernels. |
| M6 storage policy | round 1 merged (**NO-GO**); **round 2 running** | `rt-m6-storage-policy` | Round 2 fixes the validity gate to concurrent working set, preregisters before measuring, and walks the S0' -> R1 -> R1H ladder. |
| M2-M5, M7-M13 | queued | - | M2 waits on M1 cycle 1 (packed forward needs row-invariant kernels). |

## Merged to `main`
S1-opt C1 (certified, ratio 1.112) - B1 SSD KV tier (restore 104 ms vs 14.5-30 s; hard cap + leaf-first eviction; dtype in caps; scheduler E2E bitwise) - B4 scheduler policy (P99 TBT 96 to 54 ms; superpage governor; prefix-hit admission; memory split; SRPT falsified, flag off) - B2 C1+C2 - M1 row-invariance diagnostic - M6 round-1 simulator and negative result.

## Findings steering the run
1. **Single-stream decode is done.** ~71% of its 8.5 ms/token roofline, so <=28% is left. C2's 25.6% node cut bought 1.6% of step time, confirming dispatch was never the limiter.
2. **Row-invariance is nearly free except in two places.** Already bitwise row-invariant: rms_norm, softmax, top-k, rope, gather_qmm (incl. the sort path), `paged_sdpa_grouped`, and qmm at N=256. Not invariant: dense qmm (from M=2-8 by shape), lm_head (from M=2), MLX SDPA (from M=5).
3. **The decisive cost is KV re-reads, not arithmetic.** `paged_sdpa_grouped` is invariant but scales linearly in M (302 us/row at N=32k; 2,419 us at M=8) because each row group re-reads all 67 MB of KV; the arithmetic for 8 rows is ~1 GFLOP. Reading KV once for all rows is worth ~8x on that op and decides whether lossless speculation is worth **1.16x or ~2.6x**. Invariance survives because the split count comes from N, never from M.
4. **Metal 4.1 int4+E8M0**: parity 10/10, throughput falsified; the kernel runs at 1/7.8 of its own roofline (20-33 GB/s vs B0's 157). Occupancy, not the format.
5. **Batching is the remaining lever**: ~2.7x throughput ceiling at B=8, ~3.5x with 4x KV compression.
6. **Eviction policy has a crossover.** On this machine the KV budget is ~15.4 GiB, so ~23 concurrent 32k sessions. Below that, no eviction policy can win; above it, leaf-first LRU recomputes ~5.1x the compulsory floor and a clairvoyant arm removes ~71% of the avoidable work.
