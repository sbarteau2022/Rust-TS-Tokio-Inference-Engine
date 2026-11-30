# Persistent mind + unified MTP/spec loop: plan and completion tests

Version 0.1.0, 2026-11-29. Status: **PROPOSED**. Extends `docs/RT_BATCHING_TRACKS_DESIGN.md` (B1-B5). Source: owner architecture note of 2026-11-29.

## Architecture (owner, accepted)
1. **Resident layer (authoritative for the current step):** C++ PagePool + snapshot store, generation-tagged, addressed at base page P0; MLX is a compute backend only.
2. **Persistent hyperbolic store:** HyperCore and the multimodel mind are embedded SurrealDB instances (no server required) with H³×T² coordinates as native keys; MCP sync pushes to an identical hosted copy or clones one to pre-warm. Updated asynchronously or at boundary points, never on the per-token path.
3. **Unified MTP/spec decode loop:** one contract for proposing, verifying, accepting and writing back tokens, pages and boundary state; no per-family special paths once a driver is attached.
4. **Pure-Rust automaton (librarian, reranker, speculative proposer):** sole objective is prediction-error reduction; mutates only the resident set and the proposal queue; runs on a step or multi-step horizon. It owns two independent soft governors: MTP lanes and spec draft max, each with its own hysteresis band and cool-down, both under shared hard ceilings (KV pages, compute, latency).

## Review: points that must be made explicit
- **R1 Model agnosticism has two layers.** Atoms and trajectories (text/token spans, metadata, coordinates) are model-agnostic. KV pages and recurrent snapshots are not: they are valid only for one (weights digest, tokenizer digest, layer geometry, dtype). Store keys must carry that identity; cross-model byte reuse must be refused.
- **R2 Coordinates name, hashes authorize.** A hyperbolic key may locate a page, but byte reuse still requires exact-prefix chain hash + generation (L0). Nearby-but-different prefixes must never share KV.
- **R3 Lossless speculation needs verify == decode.** S1V's E-V gate failed (verify-vs-decode median NRMSE 0.055 on arm B), so greedy outputs with spec on can differ from spec off at ties. Either make verification batch/row-count invariant (Detent rule) or declare and test a tie policy. This is a release blocker for "lossless".
- **R4 Rejected drafts must roll back GDN state** (checkpoint scratchpad) as well as KV pages.
- **R5 "Prediction error" needs a unit.** Proposed primary metric: negative log-likelihood (nats/token) of verified tokens under the target model, with accepted-length per verify step and TBT as secondary metrics; Q32.31 fixed-point accounting in the automaton.
- **R6 Surreal round-trip cost is measured, not assumed.** Every store interaction on the decode path is counted per step.

## Completion test matrix (all must pass before the stack is called done)
Persistence and store
- T-P1 decode steps make zero SurrealDB calls (per-step store-call counter == 0 across 1,000 steps); writes are queued write-behind.
- T-P2 embedded cold start with no Surreal server process: hydrate, decode, E-ID bitwise vs recompute.
- T-P3 MCP clone pre-warm: clone a hosted snapshot, verify every page digest and receipt, first-token latency vs cold recompute recorded; a partial or corrupted clone is rejected block by block and the run still succeeds.
- T-P4 store unavailable or corrupt mid-run: decode continues from the resident layer; persistence resumes; no data loss for completed blocks.
- T-P5 restart hydration (existing adopt_block) bitwise; generation wrap and pinning invariants hold under concurrent write-behind.
Addressing and identity
- T-A1 hyperbolic key -> page resolution at P0 granularity for mixed superpage/base tables (B4 contract tests).
- T-A2 near-neighbor but non-identical prefix (same coordinate cell, different tokens): no KV reuse (R2).
- T-A3 cross-model: a page written by model A is refused for model B (R1); an atom written by model A is usable by model B (text-level), with a test using two different drivers.
Unified decode loop
- T-L1 spec off vs spec on: identical greedy tokens on the E-ID prompt set (requires R3 resolution); seeded sampling distributions match within a preregistered statistical bound.
- T-L2 rejected-draft rollback restores KV pages and GDN state bitwise (R4).
- T-L3 same contract for at least two model families (hybrid GDN Qwen3.6 and a dense model) with no family-specific branches in the loop.
Automaton
- T-G1 determinism: same inputs (store state, receipts, seed) -> same decisions and same proposal queue.
- T-G2 off hot path: automaton work per step bounded (preregistered µs budget) and never blocks a decode step; measured.
- T-G3 independent governors: lanes can change while draft max is held, and vice versa; each respects its hysteresis band, cool-down and the shared hard ceilings; no oscillation on a synthetic step-signal trace.
- T-G4 objective: on a fixed agent trace, automaton-on reduces verified-token NLL and raises accepted length vs automaton-off (preregistered effect size), with TBT not worse beyond noise.
- T-G5 neighborhood switching: when the error signal stays above threshold for M windows the automaton pulls a different hyperbolic region; recorded decision receipts with atom IDs.
End-to-end
- T-E1 agent workload replay (multi-turn, tool calls, shared prefixes): makespan, P99 TBT, TTFT vs current baseline; all gates above green first (red suite blocks everything).

## Amendment 2026-11-29: R3 decided (owner)
Detent-style invariant verification, not a tie policy. Every kernel and selection choice on the verify path (S1V row groups, split counts, MLX matmul/SDPA path choice, quantized-matmul tiling) must be a function of the request alone, never of row count L or batch composition, so an L-row verify is bitwise equal to L sequential decode steps. Added tests:
- T-V1 per-layer: verify rows vs sequential decode, bitwise, for L in 1..16 at ctx 1k/8k/32k (attention, GDN, MoE/quantized matmuls separately).
- T-V2 engine: E-V upgraded to bitwise (spec on vs off identical logits sha256 per accepted token) on the 12 E-ID prompts.
- T-V3 cost: invariant verify step time vs current S1V and vs L decode steps; speculation must still win at the measured acceptance rate.

## Order
B1-B5 continue. Then: R3 decision (owner) -> T-L1/T-L2 -> automaton governors (T-G1..G3) -> objective test (T-G4) -> store/MCP tests (T-P2..P4) -> T-E1.

## Amendment 2026-11-29 (owner): kernel-selection mirror (track B3a, before B3 packed forward)
- Rust/C++ computes the effective row count (superpage-adjusted) and pins the kernel/path per governor band for quantized matmul and SDPA, as S1 does for decode attention; MLX never re-decides from a transient shape.
- A small set of pre-warmed, shape-specialized variants exists for the bands actually operated in; the mirror moves in the same discrete steps as the governor.
- Two levels, both required: (1) per-band determinism: same band -> same kernel -> same bits; (2) R3 verify == decode: every row band that serves decode or verify (L <= 32) uses one row-invariant kernel family (each row reduced in the same order whatever M is), e.g. a batched quantized mat-vec in our own MSL if MLX's qmv/qmm split cannot be pinned to that. Prefill bands may use the throughput kernel (qmm/steel SDPA); they do not need equality with decode.
Tests:
- T-K1 selection receipts: per op, the selected kernel id is a function of (band, request) only; logged and asserted across mixed batches.
- T-K2 per-band determinism: same request inside different batch mixes within one band -> bitwise identical outputs.
- T-K3 row invariance (L <= 32): quantized matmul and SDPA row r of an M-row call == the same row computed alone, bitwise, M in 1..32.
- T-K4 warm-up: all band variants compiled before serving; zero JIT compiles during a 1,000-step replay (counter).
- T-K5 cost: pinned/row-invariant kernels vs MLX default per band; regression budget preregistered per band.
