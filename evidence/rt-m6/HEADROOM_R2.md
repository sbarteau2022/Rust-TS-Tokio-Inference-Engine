# M6 round 2: concurrent-pressure headroom and the hazard-correct policy ladder

Evidence label: **COMPONENT-TESTED (simulation of the KV prefix cache, not the live engine).**
Preregistration: `PREREG_R2.md`, commit `b2670212efd0daed7c425c74a396e4b14c8d10ee` (committed BEFORE any round-2 policy measurement; the arms were implemented in the next commit `4ed1a161`, the measurements came after both). Round 1 (`HEADROOM.md`, NO-GO under its frozen rule) is unedited.
Code: `src/rt/m6_r2_sim.rs`. Raw per-(variant, seed) lines: `r2_fresh_seeds.jsonl`; calibration (trace-only pressure on seeds 301-305): `r2_pressure_calibration.jsonl`.
Reproduce: `M6_SEEDS="45671 530 61392 56045 31810 23668 41878 58545 19597 4334" M6_VARIANTS="H0 S0p R1 R1H ORACLE INF H0:spill S0p:spill R1:spill H0:spillinf" cargo test --release --lib rt::m6_r2_sim::tests::m6_r2_report -- --ignored --nocapture | sed -n 's/^M6R2JSON //p'`.
Deviations from the prereg: none in thresholds, seeds, workload or arm definitions. One disclosed ordering fact: calibration of the arrival rate (pressure only, no replay) preceded the prereg commit, as the prereg states. `docs/RT_MASTER_TODO.md` (section M6) does not exist at `origin/main`, so it could not be read.

## 1. Scoping result: below the crossover there is nothing to win
Budget 16,535,624,089 B (15.4 GiB), KV 20,480 B/token, GDN state 33,030,144 B per live sequence. Concurrent sessions that fit (`crossover_sessions`):

| Context per session | KV only | KV + GDN state |
|---|---|---|
| 8k | 98 | 82 |
| 32k (671 MB KV) | 24 | 23 |
| 128k | 6 | 6 |

Eviction policy can matter only when concurrent live sessions exceed these counts. With fewer, every policy equals the compulsory floor (round 1 at 4x capacity: all arms within 2.3 % of INF). The pressure of a workload is therefore a statement about how many concurrent live sessions of what length it contains; the fresh workload below peaks at 88-105 live sessions of ~20k tokens average (peak demand 29-37k blocks vs 12,615 capacity).

## 2. Validity gate (concurrent working set, from the trace)
pressure = peak concurrent live-session KV demand / capacity; live = unfinished turn or unexpired 120 s continuation window; shared blocks counted once.

| Seed | 45671 | 530 | 61392 | 56045 | 31810 | 23668 | 41878 | 58545 | 19597 | 4334 |
|---|---|---|---|---|---|---|---|---|---|---|
| pressure x | 2.655 | 2.551 | 2.917 | 2.504 | 2.424 | 2.958 | 2.689 | 2.566 | 2.564 | 2.326 |
| peak live sessions | 103 | 95 | 105 | 88 | 98 | 99 | 105 | 90 | 92 | 89 |

**Gate PASS on all 10 seeds** (required [1.5, 4.0]; range 2.33-2.96). Seeds = 4-hex groups of the prereg commit hash. Round 1's cumulative-footprint gate read 13-15x for W1 at 3 s arrivals; the new gate separates "idle" (calibration: 5 s arrivals 1.3-1.6x, 20 s 0.5-0.7x) from pressured.

## 3. Headroom (ORACLE-leaf vs H0), recompute prefill tokens, 10 fresh seeds

| Arm | R median (min - max), millions of tokens |
|---|---|
| H0 | 90.9 (70.7 - 126.2) |
| S0' | 52.7 (39.2 - 80.8) |
| R1 | 47.4 (37.3 - 70.4) |
| R1H | 55.3 (42.3 - 89.0) |
| ORACLE-leaf | 36.3 (29.0 - 52.0) |
| INF (floor) | 10.3 (9.3 - 11.0) |

ORACLE gap vs H0 (bp) per seed: 6038, 6075, 5712, 6080, 6097, 5881, 5897, 6043, 6014, 6096. Median 6,040; min 5,712; relative spread (max-min)/median = 0.06. **(a) pass, (b) pass, (c) pass -> headroom GO** on a gate-valid workload. H0 recomputes 8.8x the compulsory floor; ORACLE removes 68 % of H0's avoidable recompute.

## 4. Ladder (paired per seed, criterion: median >= 200 bp, every seed > 0, relative spread <= 1.0)

| Rung | Median gap | min .. max (bp) | rel. spread | Verdict |
|---|---|---|---|---|
| S0' vs H0 | 4,244 bp (42.4 %) | 3,597 .. 4,910 | 0.31 | **BEATS** |
| R1 vs S0' | 1,026 bp (10.3 %) | 342 .. 1,328 | 0.96 | **BEATS** (narrow on (c): 0.96 vs limit 1.0; every seed positive, per-seed 731, 1328, 963, 1139, 893, 1291, 479, 1088, 1129, 342) |
| R1H vs R1 | -1,608 bp | -2,653 .. -1,115 | n/a | **FAILS** (worse on every seed) |

Per-seed S0' vs H0: 4553, 4010, 3615, 4361, 4492, 3597, 4459, 4035, 4127, 4910. ORACLE capture by S0' (R_H0 - R_S0') / (R_H0 - R_ORACLE): median 0.70 (0.61-0.81). No arm beat the ORACLE-leaf ceiling (R1 47.4 M vs ORACLE 36.3 M); ORACLE is a greedy leaf-first bound, not a proven optimum.

**Ladder outcome.** Structure claim (R1 > S0' > H0) holds on this workload. Geometry claim (R1H > R1) is rejected: hyperbolic shell placement with lazy shuffling loses 11-27 points to R1, and is even worse than S0' (55.3 M vs 52.7 M). Same-session regret by kind, H0 -> R1 (median, tokens): tool_result 54.3 M -> 18.7 M, tool_call 4.2 M -> 1.7 M, document 13.5 M -> 8.5 M, assistant_turn 2.9 M -> 2.5 M: the gain is tool-loop continuation, which is exactly what the hazard-correct pending-tool signal encodes.

Caveats that bound the claim. (1) R1 changes two things relative to S0' at once (summing session and cross-session reuse rates instead of taking the minimum E_next, and the depth-weighted C); no ablation was preregistered, so the gain is not attributed to V = P x C specifically. (2) The R1 margin passes (c) by a small distance and its weakest seeds are 342 and 479 bp; a different seed draw could break (c). (3) The workload is the documented synthetic W1 family at a changed arrival rate, not a recorded agent trace; online estimators are fit to the same generator family they are scored on (distribution-matched), so the S0' and R1 gains are likely optimistic relative to real traffic with non-stationary gaps. (4) Simulation of the cache only: no batching, no TBT, no pool fragmentation.

## 5. Spill vs drop on the measured SSD tier (PREREG section 8)
Per block: restore 203 us, recompute 28.2 (14.5 s/32k) to 58.9 ms (30 s/32k), write 203 us (async); P* = 0.73 % (lo) to 0.35 % (hi). Tier: 13,107 blocks (16 GiB default), LRU; "inf" = unbounded.

| Variant (median over seeds) | Recompute tokens | Restored blocks | Critical-path time lo / hi |
|---|---|---|---|
| H0 (no tier) | 90.9 M | 0 | 40,012 s / 83,662 s |
| S0' (no tier) | 52.7 M | 0 | 23,206 s / 48,522 s |
| R1 (no tier) | 47.4 M | 0 | 20,838 s / 43,570 s |
| H0 + 16 GiB tier | 17.2 M | 1.16 M | 7,781 s / 16,017 s |
| S0' + 16 GiB tier | 17.1 M | 0.56 M | 7,643 s / 15,870 s |
| R1 + 16 GiB tier | 17.3 M | 0.46 M | 7,717 s / 16,038 s |
| H0 + unbounded tier | 10.3 M (= INF floor) | 1.26 M | 4,789 s / 9,729 s |
| S0' + unbounded tier | 10.3 M (= INF floor) | 0.66 M | 4,666 s / 9,608 s |
| R1 + unbounded tier | 10.3 M | 0.58 M | 4,648 s / 9,590 s |
| INF | 10.3 M | | (recompute only) 4,532 s / 9,476 s |

How many of H0's evictions should have been spills: **by the preregistered rule, essentially all** (1,425,818 of 1,425,896 median per trace = 100.0 % on every seed): at P* = 0.35-0.73 % any block whose owner session is still plausibly continuing passes, so the rule is non-discriminating at this pressure. Ex post, 86.4-91.0 % of H0's evictions (1.26 M) were of blocks that were inserted again later in the trace, i.e. the drop was undone by recompute.

What this means for policy: with a 16 GiB tier the three arms converge (recompute 17.1-17.3 M; S0' vs H0 median +17 bp, range -141..+672; R1 vs S0' -127 bp, range -326..-8; R1 vs H0 -104 bp), and with an unbounded tier all arms equal the compulsory floor exactly (0 bp). Spilling takes the critical path from 40,012 s to 7,781 s for H0 (a factor 5.1, 80.5 % less) while the best eviction policy alone reached 20,838 s (R1, 48 % less). **At this pressure the SSD tier is worth more than any eviction policy and absorbs most of the policy gain**; policy value reappears only for the blocks that do not fit the tier (tier cap 13,107 blocks is about one pool).

Spill cost not modelled and a hard caveat: H0 spills 1.43 M blocks x 1.25 MiB = 1.7 TiB per trace, i.e. up to ~2.1 GB/s averaged over the >= 800 s arrival span, plus write amplification and endurance; SSD bandwidth contention with restores is not modelled. The P* rule ignores bandwidth, so "spill everything above 0.7 %" is an upper bound, not a plan; a bandwidth-aware spill budget (spill the highest P x C first) is the open item and would sit in R1's density order.

## 6. Per-arm verdicts
- Pressure gate: PASS (10/10 seeds, 2.33-2.96).
- Headroom (ORACLE vs H0): GO (median 6,040 bp, min 5,712, rel. spread 0.06).
- S0' (hazard-correct continuation): beats H0 (median 4,244 bp, all seeds positive, rel. spread 0.31). Round 1's S0 failure is explained and repaired: pending-tool state and a mean-residual-life estimate replace overdueness.
- R1 (V = P x C, density order): beats S0' (median 1,026 bp, rel. spread 0.96, borderline on (c), not ablated).
- R1H (hyperbolic shells + shuffling): does not beat R1 (-1,608 bp median, all seeds negative). Geometry claim rejected in this form.
- Spill tier: removes 80 % of critical-path prefill time under the stated cost model and makes policy differences < 1.3 % (16 GiB) or exactly 0 (unbounded); bandwidth not modelled.

## 7. Not decided here
Whether real traffic on the 48 GiB machine sits above the crossover (about 23 concurrent 32k sessions, 82 at 8k); recorded-trace calibration of the gap distributions and tool-loop rates; default change in the engine (this is a simulation; a default change needs its own live-engine preregistration).
