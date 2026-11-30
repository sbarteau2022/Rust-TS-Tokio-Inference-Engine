# M6 round 1: storage-policy headroom / power analysis

Evidence label: **COMPONENT-TESTED (simulation of the KV prefix cache, not the live engine).**
Code: `src/rt/m6_policy_sim.rs`. Reproduce: `scripts/bench/m6_policy_headroom.sh`.
Spec: `docs/RT_STORAGE_POLICY_DESIGN.md`. Prior failure: `docs/RT_CONTEXT_TRIE_AUDIT.md` (D1 no power, D2 no sharing, D3 no open-session notion).

## 1. Pre-stated decision rule (committed before any measurement)

Candidate workload W1 (`WorkloadCfg::w1()`), nominal capacity 12,615 blocks of 64 tokens (the 15.4 GiB KV budget), dev seeds 201-207 (7 seeds; the A/B seeds 1-5 and 101-130 are not reused). R = recomputed prefill tokens (primary metric). gap(seed) = (R_H0 - R_ORACLE-leaf) / R_H0, in basis points.

**GO (implement R1/R1H next) iff all hold:**
- (a) median gap >= 500 bp (5.00 %, the audit's HP1 threshold);
- (b) gap > 0 on every seed;
- (c) min gap >= 2 x (max gap - min gap), i.e. the margin is clearly larger than the seed-to-seed spread.

Otherwise **NO-GO**: no leaf-first eviction policy can win on W1; the output is this negative result and a redesigned workload, not an implementation.

**Workload validity gate** (a property of the workload, not a policy result): INF (unbounded cache) peak residency must be 150-400 % of capacity on every seed. If not, the workload is invalid and only its arrival rate is re-parameterised, without reading any policy gap.

S0 vs H0 is reported but is not part of the GO rule (informational: how much of the ceiling an idle-time-only signal captures).

### Workload W1 (documented sharing structure; assumptions NOT calibrated on recorded traces)
- 400 sessions, Exp(3 s) arrivals. Mix: 45 % interactive (3-10 turns, 0-2 tool loops per turn, think 3 s + Exp(22 s)), 40 % autonomous agent (1-3 turns, 5-20 tool loops per turn, tool latency 0.3 s + Exp(1.2 s)), 15 % one-shot RAG (1-2 turns, 2-3 documents, think 5 s + Exp(35 s)).
- Canonical prefix order (documents BEFORE per-session tool schema, fixing audit D2): system (3 variants, 70/20/10 %, 2,048 tok) -> documents (library of 48, Zipf(1) popularity, 2k-12k tok, sorted by id) -> tool_schema (4 variants, 1,024 tok) -> turns. Block ids are chain hashes, as in `pages::BlockManager`.
- Tool loops: user_turn -> (tool_call decode -> tool_result)* -> assistant_turn decode. Decode lengths: tool_call 40 + Exp(80) (cap 400), assistant 120 + Exp(350) (cap 2,500); tool_result 150 + Exp(0.9-1.5k) (cap 8-12k). Every request re-sends its full context; decode blocks are cached and form the next request's prefix.
- Idle gaps are real: a session between requests is "open" in the sense of audit D3 (not live, will return).
- Arrival times are fixed in the trace (nominal service 200 ms + 25 ms/decoded token), identical for all arms. Requests are processed atomically in arrival order.

### Arms
H0 leaf-first LRU (control). S0 leaf-first, evict the leaf whose owner session has the largest idle / EWMA(inter-request gap) (open tails protected, idle-time decay, per-session think-time normalisation, no future knowledge). ORACLE-leaf: evict the leaf whose next reuse is furthest in the future (ceiling for leaf-first; <= H0 is checked empirically, not proven). INF: unbounded cache = compulsory floor.

## 2. Measured results (7 dev seeds 201-207, nominal capacity 12,615 blocks unless stated)

Raw per-(arm, seed) JSON lines: `w1_nominal.jsonl`, `w1b_90sessions.jsonl`, `w1_cap4x_exploratory.jsonl` (same directory). Recomputed prefill tokens R, median and (min - max) over seeds:

| Workload | H0 | S0 | ORACLE-leaf | INF (floor) |
|---|---|---|---|---|
| **W1** (400 sessions) | 51.8 M (28.0 - 60.5 M) | 63.7 M (40.6 - 78.0 M) | 22.3 M (15.0 - 25.4 M) | 10.2 M (9.3 - 10.9 M) |
| **W1b** (90 sessions) | 3.69 M (2.45 - 10.41 M) | 3.80 M (2.27 - 12.82 M) | 2.60 M (2.02 - 5.00 M) | 2.54 M (2.02 - 2.69 M) |
| W1 @ 4x capacity (exploratory) | 10.43 M (9.47 - 11.17 M) | 10.44 M (9.39 - 11.09 M) | 10.20 M (9.28 - 10.91 M) | 10.20 M (9.28 - 10.91 M) |

Gaps vs H0 in basis points (100 bp = 1 %), per seed 201..207:

| Workload | ORACLE gap: median [min, max], spread | S0 gap: median [min, max] | INF peak / cap |
|---|---|---|---|
| W1 | **5634** [4656, 5804], 1148 | -2669 [-4461, -2259] | 1293 - 1499 % (gate FAIL) |
| W1b | **3456** [1561, 5194], 3633 | -566 [-3191, +735] | 277 - 365 % (gate pass) |
| W1 @ 4x cap | 201 [157, 250], 93 | +58 [-8, +80] | 323 - 374 % (gate pass) |

Rule evaluation (frozen thresholds: median >= 500, min > 0, min >= 2 x spread, gate 150-400 %):

| Workload | (a) median >= 500 | (b) min > 0 | (c) min >= 2 x spread | gate | Verdict |
|---|---|---|---|---|---|
| W1 | pass (5634) | pass | pass (4656 >= 2296) | **FAIL (1293-1499 %)** | invalid workload, no verdict |
| W1b | pass (3456) | pass | **FAIL (1561 < 7266)** | pass | **NO-GO** |
| W1 @ 4x cap | **FAIL (201 < 500)** | pass | pass | pass | **NO-GO** |

### Verdict: NO-GO under the rule as frozen (no gate-valid workload passes)

The number that decided it: on the only gate-valid workloads, W1b fails (c) (min gap 1,561 bp < 2 x 3,633 bp spread) and W1 at 4x capacity fails (a) (median 201 bp < 500 bp). R1/R1H are NOT implemented this round.

This is a literal reading and the reader should not stop there. What the numbers actually say:

1. **The gate metric was mis-specified (my error, stated openly).** INF peak residency is the cumulative footprint of the whole trace, not the concurrent working set, so it measures trace length, not eviction pressure. W1 at 4x capacity passes the gate yet nothing needs evicting at that size (all arms within 2.3 % of the compulsory floor): the gate cannot tell a pressured cache from an idle one. The W1b volume (90 sessions) was chosen after I had seen the W1 gaps (the run printed gap and gate together), so it is not blind; the thresholds were not changed.
2. **Headroom is a pure function of concurrent working set / capacity.** Where the open-session working set exceeds capacity (W1 nominal) the ceiling is large and stable: median 56 %, every seed >= 46.6 %, spread 11.5 points, passing (a)-(c). H0's recompute is 5.1x the compulsory floor; the ORACLE removes 71 % of the avoidable recompute (H0 minus INF, medians). Where it fits (4x capacity) there is nothing to win. Whether real agent traffic on the 48 GiB machine sits in the pressured regime is the open empirical question, not an eviction-policy question.
3. **Same-session regret dominates (as in the audit's D3).** W1 seed 201, H0: 48.0 M of 60.5 M recomputed tokens are same-session regret (tool_result 30.8 M, document-trunk blocks of the session's own prefix 9.6 M, tool_call 2.5 M, assistant_turn 2.3 M); cross-session regret is only 1.5 M; compulsory 10.7 M. ORACLE cuts same-session regret to 13.5 M. There is little cross-session sharing to protect (cross-session hits are 13-17 % of hit tokens); the lever is open-session tail retention, exactly the D3 finding.
4. **S0 as specified LOSES to H0** at W1 nominal (median -26.7 %, all seeds negative; W1b mixed; neutral at 4x). Explanation: with near-memoryless inter-request gaps, "overdue" (large idle / gap) carries no information about the remaining time to return, which is about the mean gap itself; ranking by idle/gap evicts fast agent loops mid-flight and protects slow humans, the opposite of what saves tokens. Round 2 must use a hazard-correct signal (expected return time, P(session continues), tool-loop pending state), not normalised overdueness.
5. ORACLE <= H0 held on all 21 seed/workload cells, and by the unit test on 4 seeds x 3 capacities. It is empirical, not a theorem (greedy furthest-next-use on a prefix tree is not provably optimal), so the ORACLE number is a ceiling for leaf-first policies only up to that caveat.

### Redesign for round 2 (pre-statement proposal, needs the owner's sign-off and FRESH seeds)
- Replace the gate with a working-set gate: peak concurrent open-session footprint (sum of blocks of sessions that have a future request, computed from the trace) must be 150-400 % of capacity. Keep thresholds (a)-(c). Re-evaluate (c) on >= 10 fresh seeds at fixed 400-session length (the W1b spread came from a 90-session trace dominated by ramp-up transients); consider a relative-spread form of (c) for large gaps and state it before running.
- Calibrate the concurrency and idle-gap assumptions against a recorded agent trace; W1 is documented but synthetic.
- Arms for round 2: H0, S0' (hazard-correct session signal), R1 (V = P x C with calibrated P), ORACLE-leaf; R1H only after R1 > S0' > H0.

## 3. Closed-form bounds (implemented and unit-tested in `m6_policy_sim.rs`)

**Capacity.** KV = 10 attention layers x 2 (K,V) x 2 heads x 256 dims x 2 B = **20,480 B/token** (1.25 MiB per 64-token block). Usable budget ~15.4 GiB = 16,535,624,089 B -> **807,400 tokens = 12,615 blocks**. GDN recurrent state is ~31.5 MiB (33,030,144 B) per sequence regardless of length = the KV of 1,613 tokens, so concurrency costs 31.5 MiB x N_seq off the top (64 sequences = 1.97 GiB = 12.8 % of the budget). A snapshot every S tokens adds state / (S x 20,480 B) of overhead on the KV it covers: S = 1,024 gives 157 %, S = 4,096 gives 39.4 %, S = 16,384 gives 9.8 %, so block-aligned boundary snapshots must be sparse (the simulation counts KV only; snapshots are not modelled and would reduce effective capacity further, which only increases pressure).
Weights 18.63 GiB + 15.4 GiB KV = 34.0 GiB, leaving ~14 GiB for OS, MLX scratch and activations on a 48 GiB machine.

**Spill vs drop.** Spill beats recompute iff restore < recompute per hit. Measured (B1) 104 ms restore vs 14.5-30 s recompute for a 32k prefix: 139x-288x, i.e. 3.2 us vs 0.44-0.92 ms per token. With asynchronous writes of cost w (assume w ~ restore = 104 ms), spilling pays iff P(reuse) x (recompute - restore) > w, i.e. **P* = w / (recompute - restore) = 0.72 % (14.5 s) to 0.35 % (30 s)**. Any block with more than ~1 % chance of reuse should be spilled rather than dropped; the SSD tier turns most eviction decisions from "lose C tokens" into "pay 0.7 % of C", which shrinks the regret that any eviction policy can recover (it bounds the value of a perfect policy from above by ~1/140 of the recompute it saves, for blocks that fit the SSD tier). Policy therefore matters most for the blocks that do not fit warm tiers.

**Knapsack ordering.** V = P(reuse) x C. Per block, bytes are equal (1.25 MiB), so density order = order by P x C. Marginal loss from evicting a leaf is the tokens of that block (C = 64) if the session returns and the chain is cut there; so for chain blocks C is constant and the ordering reduces to ordering by P(return before the slot is needed); P(reach depth j) is non-increasing in j along a chain, so the unconstrained top-V set is already a down-set (prefix-closed) and **leaf-first costs nothing against the unconstrained knapsack** (unit test `knapsack_order_is_prefix_closed_for_monotone_reach`). Consequences: (i) the whole policy problem is the estimation of P(return), (ii) C only breaks ties across kinds with different recompute costs (e.g. an interior-document leaf re-prefilled at lower attention cost vs a deep tail at higher cost per token at 32k+ contexts), (iii) the frozen A/B failure was a wrong P (H0t type ranks, H1 distance), not the structure.
