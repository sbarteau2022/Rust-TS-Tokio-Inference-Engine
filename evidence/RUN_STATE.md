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

## Update 2026-11-30 ~00:30 — M6 round 2 merged (6a3f3eb)

Preregistered before measurement; pressure gate passed on all 10 fresh seeds (2.33-2.96 concurrent live KV / capacity).

| Arm | Recompute tokens | vs previous rung |
|---|---|---|
| H0 leaf-first LRU (today's default) | 90.9 M | - |
| S0' hazard-correct continuation | 52.7 M | **+4244 bp over H0** |
| R1 value model | 47.4 M | +1026 bp over S0' (borderline spread, unablated) |
| R1H hyperbolic placement | 55.3 M | **-1608 bp — worse than R1 on every seed** |
| ORACLE-leaf (headroom) | 36.3 M | - |

7. **Structure wins, geometry loses.** S0' captures 70% of the oracle headroom from one idea: an unanswered `tool_call` means the session is nearly certain to continue, so its tail must not be evicted. Hyperbolic placement lost to a plain value model and even to S0'. With the earlier withdrawn context-trie A/B that is two independent failures; **R1H is closed unless the owner reopens it.**
8. **The SSD tier dominates every eviction policy.** A 16 GiB tier cuts critical-path prefill by 80%; the best policy alone manages 48%. With the tier present, the policy arms converge within 1.3%, and an unbounded tier erases the policy gap entirely. Implication: paging beats cleverness, so S0' plus the tier is the architecture and further policy sophistication has little left to win.
9. **That conclusion is not yet paid for.** The simulation wrote ~1.7 TiB per trace with SSD write bandwidth and endurance unmodelled, so the 80% is an upper bound and the P* spill rule marked ~100% of evictions as spills (non-discriminating). Round 3 charges the write cost, derives an admissible spill rate, and replaces the rule with a second knapsack on write bandwidth. Round 3 also lands S0' in the real scheduler behind a flag.
10. **Crossover confirmed on the real machine's numbers** (concurrent sessions, KV only / with GDN state): 8k 98/82, **32k 24/23**, 128k 6/6.

## Update 2026-11-30 ~01:1x — M1 cycle 1 merged (b2b7e84): my bound was wrong

I predicted multi-row attention was KV-bandwidth bound, so reading KV once would make invariant verify nearly free. **Falsified.** With the K/V loads removed entirely, M=1 drops only 340 to 224 us and each extra row still costs ~345 us; sharing K/V across rows in registers made it 3-5x SLOWER. The binding constraint is the **serial dependency in the online softmax** (running max/sum per key, plus simd_sum and two exps per key per row), which cannot be hidden at one row per simdgroup while reproducing the M=1 reduction order. That is structural to "match the legacy order", not a tuning failure.

| | M=1 | M=8 at N=32k | ratio |
|---|---|---|---|
| `rt::paged_sdpa_rows` (new, invariant) | 333 us | 2361 us | 7.08x (gate was <=1.5x) |
| `paged_sdpa_grouped` (existing, invariant) | - | 2391 us | - |
| MLX tiled SDPA (not invariant from M=5) | - | 344 us | - |

Correctness gates both passed: `paged_sdpa_rows` and `qmv_rows` are bitwise equal to M=1 for every M in 1..32. The kernels are kept as the invariant fallback; the engine was not touched.

11. **The price of exactness is now the central question.** A verify step at N=32k costs ~35.6 ms invariant vs ~15.4 ms non-invariant, so bitwise-lossless speculation is worth ~**1.17x** where tie-equivalent speculation is worth ~**2.7x**. The owner chose Detent-style bitwise exactness before this factor of ~2.3 was known, so cycle 2 measures the actual divergence rate per 1,000 tokens on real logits (with the top1-top2 ULP gap for every divergence) to show what "tie-equivalent" would really concede.
12. **Two options that cost no exactness are being measured alongside it**: a context-length/acceptance-rate crossover table so the M4 governor can switch speculation on only where invariant verify already pays, and a canonical-kernel prototype (FlashAttention-style key tiling, split schedule fixed by N) where invariance comes from sharing one kernel instead of matching a legacy order. The prototype trades away U-BIT (bitwise agreement with MLX), so it is measured and left unwired for the owner to decide.

## Update 2026-11-30 ~02:0x — M6 round 3 merged (9d48c24): endurance is the binding constraint

Write speed measured on this machine (F_NOCACHE + fsync): 6.37-8.98 GB/s, no cliff.

13. **The 80% survives bandwidth but fails endurance.** With writes charged the critical-path prefill cut holds at 80.5% (H0) / 80.9% (S0'). But spill-all writes **0.78 TiB per busy hour** (0.46 for S0'), which burns a 600 TBW budget in **29 days** (49 for S0') of saturated load. The admissible rate for a 3-year life is ~6.3 MB/s of wall time (25 MB/s at 25% duty), about 9% of S0' evictions. **Endurance binds 100-1000x before bandwidth** — on consumer hardware that is the real limit on SSD-backed KV tiers, and it is a paper-worthy result in its own right.
14. **Under that budget, simple and big beats clever and small.** Chain-closed capped spill reaches 57% at 6 MB/s and 66.5% at 25 MB/s, keeping 46-74% of spill-all's gain for 15-48% of the bytes. The value-ranked knapsack was NOT supported — within 1.5 points of a plain first-come cap — so the scheduler defaults to the simple cap. A 64 GiB write-once tier reaches 88.1% against an 88.7% floor for only 0.21 TiB per trace: **capacity beats selectivity**.
15. **Three for three tonight, simplicity won**: SRPT falsified, hyperbolic placement rejected, value-ranked knapsack unsupported. Worth noticing as a pattern; not a reason to stop testing.
16. **S0' is in the real scheduler**, default OFF, leaf-first kept, spill wired through `take_spill_io` / `driver::drain_spills`, with deterministic tests including flag-off identity with today's behaviour. No production caller binds sessions yet and it has not run on the live engine.
17. **One open item could overturn 13 and 14**: GDN snapshot bytes (~31.5 MiB each) are not yet charged and could multiply write volume up to ~26x. Round 4 charges them at their real cadence (B1's receipts suggest snapshots are sparse — one per restore point, ~35 MB of a 705.8 MB restore), models content-addressed dedup (a block already on disk costs zero writes, so writes are bounded by unique blocks, not churn), re-confirms the post-hoc fixes on fresh seeds, and produces a tier-sizing recommendation.
