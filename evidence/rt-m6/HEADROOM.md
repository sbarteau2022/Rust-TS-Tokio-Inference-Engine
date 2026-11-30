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

## 2. Measured results

(pending)

## 3. Closed-form bounds

(pending)
