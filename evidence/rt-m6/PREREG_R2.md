# M6 round 2: PREREGISTRATION (committed before any round-2 policy measurement)

Evidence label: **COMPONENT-TESTED (simulation of the KV prefix cache, not the live engine).**
Round 1 verdict (`HEADROOM.md`, NO-GO under its frozen rule) is published as-is and is NOT edited. This is a new, separately preregistered question: the round-1 instrument (cumulative-footprint gate, absolute 2x spread form) was wrong; the question was not.
Code: `src/rt/m6_r2_sim.rs` (round 1's `m6_policy_sim.rs` is only extended by one trace field, `Req.tool_call`, and a `pub` on `service_ms`; round-1 results are unaffected).
Note: `docs/RT_MASTER_TODO.md` does not exist in this tree at `origin/main` (102fda8), so section M6 could not be read; this prereg is built from the task statement, `HEADROOM.md` and `RT_STORAGE_POLICY_DESIGN.md`.

## 0. Order of events (the commit order is part of the evidence)
1. Before this file: the pressure instrument (trace-only, no replay, no policy arm) was written and used to choose ONE workload parameter (mean arrival) on calibration seeds 301-305. Output: `r2_pressure_calibration.jsonl`. No H0/S0/ORACLE replay was run in round 2 before this commit. The calibration read only trace-derived pressure.
2. This commit: prereg + calibration + instrument. No S0', R1, R1H or spill code exists yet.
3. Later commits: arms implemented against the specifications below; measurement on fresh seeds derived from THIS commit's hash.

## 1. Regime (scoping result, stands on its own)
Machine: 48 GiB Mac, Qwen3.6-35B-A3B Q4, weights 18.63 GiB, KV+state budget 15.4 GiB, KV 20,480 B/token, GDN state 31.5 MiB per live sequence. Eviction can only matter when concurrent live demand exceeds capacity. The crossover (concurrent sessions that fit) is computed in code (`crossover_sessions`) and reported at 8k / 32k / 128k with and without GDN state.

## 2. Validity gate (property of the workload, not of any policy)
**pressure = peak CONCURRENT live-session KV demand / pool capacity**, required in **[1.5, 4.0]** on every fresh seed.
- Live: a session is live from the arrival of a request until its completion, and across the gap to its next request iff that gap is <= `LIVE_WINDOW_MS` = 120 s (the continuation window); if the gap is longer it expires 120 s after completion; after its last request it is live only until completion. Equivalently: an unfinished turn or an unexpired continuation window.
- Demand: the blocks (prompt + decode, 64 tokens each) of the session's most recent request, union over live sessions (shared blocks counted once). Peak over the trace. Computed from the trace only (`live_pressure`), never from cumulative allocation or a replay.
- Failure on any fresh seed = workload INVALID for that round: the result is reported as invalid; no re-parameterisation after fresh seeds are drawn.

## 3. Workload (fixed)
Round 1's W1 structure (400 sessions, class mix, canonical prefix order, decode/tool-result distributions) unchanged. ONLY the arrival rate is changed, to **mean_arrival_ms = 2000** (W1 was 3000). Capacity 12,615 blocks of 64 tokens. Trace length fixed at 400 sessions. Choice from calibration seeds 301-305 (pressure x1000): 1500 ms: 3133-3547; **2000 ms: 2474-2834**; 2500 ms: 2071-2468; 3000 ms: 1754-2145; 5000 ms: 1311-1580. 2000 ms puts every calibration seed in the middle of the gate with margin both sides.

## 4. Seeds
10 fresh seeds: seed_i = decimal value of the i-th group of 4 hex digits (i = 0..9, left to right) of the 40-hex-digit hash of the commit that adds this file. If a seed duplicates another or any used earlier seed (1-5, 101-130, 201-207, 301-305), add 65,536 to it. Drawn after this file is committed; not before.

## 5. Headroom criterion (ORACLE-leaf vs H0), recompute prefill tokens R, gap_i = (R_H0 - R_ORACLE) / R_H0 in bp
GO iff gate valid AND
- (a) median gap >= 500 bp;
- (b) gap_i > 0 for every seed;
- (c) **relative** spread: (max - min) / median <= 1.0.
Why (c) changed: round 1's form `min >= 2 x (max - min)` requires the absolute spread to be at most half the minimum, i.e. a coefficient of variation near 0.2; at the variances this workload class produces (W1b min 1,561 bp, spread 3,633 bp) it is unsatisfiable by construction and says nothing about whether the margin is real. A relative spread bounds noise in units of the effect itself, scales with the effect size, and is stated before any fresh data. (b) already guards sign.
If headroom is NO-GO the ladder is not entered: nothing is left to win.

## 6. Arms (all leaf-first, mandatory; ties broken by LRU then block id)
- **H0** leaf-first LRU (control, = round 1).
- **ORACLE-leaf** furthest-next-use among leaves (= round 1), INF = unbounded cache.
- **S0'** hazard-correct continuation, all integer, causal (no future knowledge). Online state per session: phase (PENDING if its last decode was a tool_call, AWAITING if an assistant_turn, DEAD after expiry), last completion time, turns completed, used-tools flag. Population estimators learned online from the trace so far:
  - gap histograms (quarter-octave log bins of milliseconds, count and sum per bin): HT = gap tool_call completion -> next request; HU[tools flag] = gap assistant_turn completion -> next request.
  - mean residual life MRL(idle) = (sum of gaps in bins strictly above idle's bin - idle x their count) / their count; if fewer than 3 samples above, tau = max(idle, 1 s) (heavy-tail rule); if the histogram holds < 8 samples total, priors tau_tool = 1.5 s, tau_think = 20 s. tau >= 100 ms.
  - P(continue): PENDING: counts (cont, end) per population, prior (99, 1), end recorded when a tool_call is unanswered after CUT_TOOL = 60 s (session becomes DEAD); AWAITING: counts per (tools flag, min(turns completed, 8)), prior (1, 1), end recorded when idle > CUT_THINK = 180 s (session becomes DEAD); continue recorded at next arrival.
  - E_next(session) = tau x 1e6 / max(p_ppm, 1000); DEAD = infinity.
  - Cross-session term per cached block: cross_hits (hits by non-owner sessions), birth time; tau_x = (now - birth + 10 s) / cross_hits (infinity if 0).
  - Eviction key (larger = evict first) = min(E_next(owner), tau_x). Pinned blocks of the current request are never victims.
- **R1** (only implemented and run if S0' beats H0, section 7): V = P(reuse) x C(recompute) knapsack under the hard ceiling. Per leaf: reuse rate rho = p_ppm(owner) x 1e6 / tau(owner) + cross_hits x 1e6 / (age + 10 s) (ppm per ms; session term 0 if DEAD); C = 64 x (32,768 + position_tokens) / 32,768 (attention-aware recompute cost of the block at its depth). Evict the lowest value density C x rho. No parameters beyond S0' and these constants.
- **R1H** (only if R1 beats S0'): R1 with hyperbolic placement: each block carries a shell = floor(log2(C x rho + 1)) (radius from the origin: high value near the origin, low at the horizon), recomputed ("dynamic block shuffling") whenever the block or its owner session is touched or its owner's phase changes, NOT continuously; a new block inherits its parent's shell until first computed. Evict the outermost shell first, LRU within a shell.

## 7. Ladder criterion (paired per seed; X beats Y)
gap_i(X vs Y) = (R_Y - R_X) / R_Y in bp. X beats Y iff median gap >= **200 bp**, gap_i > 0 on every seed, and (max - min) / median <= 1.0. Order: S0' vs H0; R1 vs S0' only if the first holds; R1H vs R1 only if the second holds. Structure claim = R1 > S0' > H0; geometry claim = R1H > R1. If a rung fails the ladder stops there and that is the result. Secondary (reported, not decisive): ORACLE capture fraction (R_H0 - R_X) / (R_H0 - R_ORACLE), and per-kind regret.

## 8. Spill vs drop (SSD tier, wired to measured numbers)
Spill iff p_hat_ppm x (recompute - restore) > write, per 64-token block, with p_hat the S0' estimate for the block (max of owner session P(continue) and cross-session reuse probability within 180 s). Costs: restore 104 ms per 32k tokens = 203 us/block; recompute 14.5-30 s per 32k = 28.2-58.9 ms/block (both reported); asynchronous write = 203 us/block; so P* = 0.35-0.72 %. Tier capacity: 13,107 blocks (RT_KV_SSD_MAX_BYTES default 16 GiB / 1.25 MiB; an unbounded variant is also reported); the tier is LRU, a restore re-inserts the block into the pool. Reported on H0 and on the best ladder arm: critical-path time = recompute tokens x 0.44-0.92 ms + restored blocks x 203 us; and, for H0 without a tier, how many evictions had p_hat >= P* (should have been spills) and how many evicted blocks were in fact reused later (ex-post).

## 9. Reporting rules
Every table is per seed and median/min/max; the verdict for each arm uses only the criteria above. No threshold, seed set, or workload parameter changes after this commit; any deviation is recorded in HEADROOM_R2.md as a deviation. A negative or invalid result is reported as such.
