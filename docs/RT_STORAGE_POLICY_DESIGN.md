# RT storage policy: formal design

Version 0.1.0, 2026-11-29. Status: **PROPOSED** (needs its own preregistration before any default change). Builds on `RT_CONTEXT_TRIE_AUDIT.md` (RCSP proposal, withdrawn A/B) and the owner's four-axis note of 2026-11-29.

## 0. Ground truth so far (do not lose)
- In the withdrawn A/B, H1 (hyperbolic) and H0t (typed) recomputed MORE than H0 (leaf-first LRU). Cause: neither modelled session continuation; the evicted blocks were open-session tails (same-conversation regret H1 vs H0: user_turn 11,831 vs 6,755; tool_result 5,037 vs 991). A wrong value model, not "structure is useless".
- Leaf-first protected shared headers structurally (system blocks were never evicted by any leaf-first arm).
- Therefore: H0 stays the default and the control arm until a structured policy beats it on a preregistered workload. "LRU is never right" is a hypothesis here, not a result.

## 1. Two stores, two policies
| | KV / recurrent store (L0) | Atom / trajectory store (mind) |
|---|---|---|
| Content | exact K/V bytes + GDN snapshots | spans, tool calls/results, solutions, trajectories, metadata |
| Validity | one model identity (weights, tokenizer, geometry, dtype) | model-agnostic |
| Reuse authority | exact chain hash + generation only | content hash (collapses duplicates across drivers) |
| Structural constraint | prefix tree: leaf-first is mandatory (evicting an interior node orphans its subtree) | DAG: no structural constraint beyond dependency closure for pinned trajectories |
| Value unit | expected prefill tokens saved | expected prediction error saved (nats) |

## 2. Four axes (owner), made precise
A1 Identity and address (immutable): AtomID/TrajectoryID; H³×T² coordinate (locator, never reuse authority); generation; content hash (atoms) or chain hash (KV).
A2 Typed relational DAG (weighted edges, appended, never rewritten): `solution_family` (first-class edge, not the root), `tool` (produced_by / consumed_by), `context` (member_of session/document/turn), `depends_on` / `enables` / `next` / `co_occurs`, `error_contribution` (receipts below). No single hierarchy; physical clustering in SurrealDB may follow hyperbolic locality + solution family purely for scan efficiency.
A3 Utility signals (read by the automaton), each with a unit and an estimator:
- u_err: prediction-error reduction attributed to the item (nats/use; see §3);
- u_reach: reachability from the live frontier: dependency depth and fan-in/fan-out in the live DAG, including open sessions (continuation probability decaying with idle time; the term the withdrawn A/B lacked);
- u_dist: hyperbolic distance from the active frontier (dimensionless; only after calibration shows it predicts reuse);
- u_age: recency/frequency as a weak aging term so unused leaves age out;
- c_size: resident bytes (cost, drives the hard ceiling).
A4 Tiers: hot resident (PagePool + boundary state) -> warm (SSD page tier B1 for KV; embedded SurrealDB for atoms and metadata) -> cold (MCP-synced clone). Same address space across tiers.

## 3. Credit assignment for prediction error (the hard part)
- Observable signal: proposer receipts. When the automaton proposes drafts from an atom/trajectory, the verified accepted tokens and their target-model log-probs are logged with the atom IDs; u_err = accepted tokens × mean NLL saved vs the baseline proposer, as an exponentially decayed average (fixed-point Q32.31).
- Items never surfaced earn no credit, so a small preregistered exploration share is required (otherwise the policy can never learn a new item's value).
- Counterfactual checks (periodic ablation: same step with the atom withheld) calibrate the attribution; no claim of error reduction without them.

## 4. Decision rules
- Value: V(v) = P_reuse(v | A2, A3) × C(v), with C = recompute tokens (KV) or expected nats (atoms). P_reuse is a calibrated estimator (logistic or isotonic fit on dev traces), not hand-set weights (the H0t failure).
- Eviction/spill = knapsack under the hard ceiling: keep the max-V set whose bytes fit the tier cap; KV candidates restricted to leaves; recency only as tie-break and aging.
- Spill vs drop: spill to warm when expected reuse × restore cost < expected reuse × recompute cost (B1 measured restore ~151 ms vs ~30 s recompute for 32k).
- Restore priority: highest V first, lazily on a hit.
- Determinism: same inputs (DAG state, receipts, seed) -> same decisions.

## 5. Preregistration requirements (before any default change)
Arms: H0 leaf-LRU (control); S0 session-aware leaf-LRU; R1 value model without geometry; R1H value model + hyperbolic placement; ORACLE-leaf (headroom). A geometry claim needs R1H > R1; a structure claim needs R1 > S0 > H0.
Workload: recorded or documented agent traces (tool loops, multi-session shared documents, calibrated idle gaps, real decode lengths); headroom/power analysis first (ORACLE-leaf gap over H0 must exceed the effect threshold).
Metrics: recomputed prefill tokens (primary for KV), accepted draft tokens and verified NLL (primary for atoms), P99 TBT and TTFT (guards), bytes resident vs cap.
Tests: leaf-first invariant; no cross-model KV reuse; content-hash collapse of atoms across drivers; hard-cap enforcement under adversarial inserts; determinism; exploration share honoured.
