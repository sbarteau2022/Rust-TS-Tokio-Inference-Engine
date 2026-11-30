# RT completion plan: from working engine to a defensible systems paper

Version 1.0.0, 2026-11-29. Status: **PROPOSED** (owner sets gates, rounds and budget per campaign).
Scope: everything still required to (a) finish the implementations started this session, (b) land the Metal 4.1 int4+E8M0 path, (c) close the seven paper weak links, and (d) pass a benchmark battery against today's shipping Apple-silicon engines.

## 0. Ground rules for this run

**R0.1 Math decides hard questions.** Before any implementation cycle: write the closed-form bound (bytes moved, roofline, Amdahl share, acceptance-rate algebra), state what the bound permits, and derive the falsifier from it. If the bound says the gain is impossible, the cycle is not run; the bound is recorded instead. Units on every quantity. No claim of "faster" without the ceiling it is measured against.

**R0.2 Quality gate = competitive, often better.** A phase is done when, on the battery in §9, our engine is within noise of the best shipping baseline on every metric and strictly better on a majority, at matched model, quantization, prompts, machine and quiet-environment conditions. "Beats the baseline" is a measured median with a bootstrap CI that excludes parity, not a single run.

**R0.3 Evidence labels.** PROPOSED / COMPONENT-TESTED / LIVE-MEASURED / QUALIFIED. Failed and partial attempts stay in the failure ledger. Only complete judge-passing runs enter final comparisons.

**R0.4 Gate discipline.** Timing gates are paired (candidate vs committed baseline, interleaved, ratio metric, quiet machine incl. GPU-idle). Correctness gates are bitwise where the arm claims exactness, and preregistered-tolerance where it does not. A red suite blocks everything downstream.

**R0.5 Review.** No agent approves its own candidate. Each cycle's review is independent of its author.

## 1. State at the start of this run (2026-11-29, `main` @ be62b78)

Merged and on main:
- **S1 paged decode** (certified baseline): bitwise equal to MLX SDPA, chain32 ratio median **1.112×** at 32k (was 2.22×). Adversarial audit left OPEN for sub-1.00 work.
- **B1 SSD KV tier**: verified bf16 page/snapshot files, parallel restore **104 ms vs 14.5–30 s recompute** for a 32k prefix (~1/140–1/190), hard size cap + leaf-first eviction, dtype in engine caps, scheduler end-to-end restore bitwise.
- **B4 scheduler policy**: VelServe calibrated budget + budget-sized recurrent chunks (**P99 TBT 96 → 54 ms**, P99 TTFT −10…−18% in calibrated replay), superpage band governor under the P0 addressing contract, prefix-hit admission with incremental index, memory split. SRPT implemented and **falsified**, kept flag-off.
- **B2 C1**: in-place host writeback into C++-owned PagePool/SnapshotStore; bitwise; paired step −3.5…−6%, writeback 1.5 → 0.48 ms/step, prefill-chunk writeback 41–85 → 1–6 ms.

In flight:
- **B2 C2/C3** (graph-node and CPU reduction; adopt GDN kernel output buffers).

Measured constants this plan depends on (LIVE-MEASURED unless noted):
- Model Qwen3.6-35B-A3B Q4: 40 layers (10 full attention, 30 gated-DeltaNet), MoE 256 experts top-8, weights **18.63 GiB**, **KV 20,480 B/token**, GDN state **≈31.5 MiB/sequence**.
- Decode step at 8k: **11.9–12.4 ms**; at 32k: **14.4–15.0 ms**; graph nodes/step **2,973**; executor-thread CPU **≈7 ms**.
- Prefill: 2048-token chunk **1.29 s** at ctx 0 → **2.13 s** at 30k (**≈1.2k tok/s** at 32k).
- Machine: 48 GiB unified memory; SSD **11.6–12.0 GB/s** uncached; KV-attention bandwidth ceiling **≈157 GB/s** (B0 at 32k).
- Metal 4.1 Split-KV (int4+E8M0): **parity 10/10 PASS**; throughput hypothesis **FALSIFIED** — chain32 at 8k 178.7 µs vs B0 112.0, at 32k 889.2 vs 427.6, at 128k 2177.7 vs 2301.7 (wins only at 128k, 5%). Effective bandwidth **20–33 GB/s** against B0's 117–157.

## 2. Bounds that set the targets (R0.1)

**B-1 Decode roofline.** Active weights ≈3B params at ≈4.5 bits ≈ **1.7 GB/token**. At 200 GB/s achievable that is an **8.5 ms/token floor**; measured 11.9 ms at 8k ⇒ we are at **≈71% of roofline**, so all remaining single-stream CPU/dispatch work (B2 C2/C3) can win **at most ≈3.4 ms/step (28%)**. Anything claiming more is wrong.

**B-2 Batching is the big lever.** Weight bytes amortize across the batch. At B=8 with 32k contexts: weights 1.7 GB + KV 8×32k×20,480 B = 5.4 GB per step ⇒ 7.1 GB for 8 tokens ⇒ at 200 GB/s **≈4.4 ms/token** vs 11.9 single-stream ⇒ **≈2.7× throughput ceiling at B=8** (≈3.5× if KV is compressed 4×). This is the packed-forward (B3) payoff and the paper's headline systems claim.

**B-3 Metal 4.1 int4 headroom.** int4+E8M0 is 4.25 bits/elem vs 16 ⇒ **3.76× fewer KV bytes** (17.8 MB vs 67.1 MB at 32k). At B0's 157 GB/s that is **113 µs**, i.e. **0.26× B0**. Measured 889 µs ⇒ the kernel runs at **1/7.8 of its own ceiling**. The format is not the problem; occupancy (half-empty 16-row tiles at GQA group 8) and the serial D loop are. Target: **≤0.50× B0 at 32k** (≤214 µs, ≈83 GB/s), stretch ≤0.30×.

**B-4 Speculation.** With draft length D, acceptance a, draft cost ratio c: speedup ≈ (1+aD)/(1+cD). MTP-class a·D ≈ 1.9 accepted/step at c≈0.15, D=4 ⇒ **≈1.8×**. Lossless requires verify ≡ decode bitwise (Detent rule), else the claim is "lossless except ties".

**B-5 Prefix restore.** 32k prefix = 671 MB bf16 KV. SSD 11.6 GB/s ⇒ **≈58 ms floor**; measured 104 ms ⇒ **56% of ceiling**, remaining headroom ≈1.8×. Recompute is 14.5–30 s ⇒ restore wins by **140–290×** whenever the prefix is cached.

**B-6 Memory envelope.** 48 GiB − 18.63 GiB weights − ≈2 GiB working ≈ **15.4 GiB** for KV+state ⇒ bf16: **23 sequences at 32k**, 6 at 128k, 3 at 262k. int4: ×3.8. IsoQuant 3-bit: ×5.2. A 7B dense model would cost **≈57 KB/token** of KV (2.8× ours) — switching models makes memory worse, not better.

## 3. Phase P0 — finish B2 (in flight)

| Cycle | Work | Gate | Falsifier |
|---|---|---|---|
| C2 | Remove no-op reshape/astype/contiguous on the hot path; fuse per-layer elementwise with `mx::compile` where bitwise-safe | graph_nodes −25%+, paired `step_ratio` < 1 beyond noise, E-ID bitwise | If step_ratio ≥ 0.97 after node count halves, dispatch is not the limiter (B-1 says ≤28% total); stop and record |
| C3 | GDN kernel writes bf16 state into the snapshot row / adopt kernel output buffers (removes the ≈94 MB/step copy) | writeback ≤0.15 ms/step, E-ID bitwise, B1 `sched`+`eid` still pass | If ≥0.3 ms persists, the copy is structural; record and close B2 |
| C4 | `host_row` native unit test + sole-owner assertion on the pool buffer before `data<>()` writes (from C1 review) | native tests pass | — |

## 4. Phase P1 — invariance foundation (B3a + Detent/R3)

Prerequisite for packed forward **and** for lossless speculation. Two levels:
1. **Per-band pinning.** Rust/C++ computes the effective row count and pins kernel/path per governor band for quantized matmul and SDPA; pre-warmed shape-specialized variants per band; MLX never re-decides from transient shape.
2. **Row invariance for L ≤ 32** (decode and verify bands): one kernel family that reduces each row in the same order whatever M is — most likely our own MSL batched quantized mat-vec if MLX's qmv/qmm split cannot be pinned. Prefill bands keep the throughput kernels.

Gates: **T-K1** selection receipts are a function of (band, request) only; **T-K2** same request in different batch mixes → bitwise identical; **T-K3** row r of an M-row call == that row alone, bitwise, M∈1..32, for quantized matmul and SDPA; **T-K4** zero JIT compiles in a 1,000-step replay; **T-K5** per-band cost against MLX default with a preregistered regression budget.
Then **T-V1/V2/V3**: per-layer verify-vs-sequential bitwise for L∈1..16 at 1k/8k/32k; engine E-V upgraded from tolerance to bitwise; invariant-verify step cost must still beat L decode steps at the measured acceptance rate (B-4).

## 5. Phase P2 — packed ragged forward (B3)

One `[ΣL, d]` pass per layer for projections/MoE/norms using `cu_seqlens`; attention and GDN per sequence; serial executor retained behind a flag as the bitwise reference. Batched S1 decode (per-sequence block tables and context lengths in one launch) lands here.
Gates: batch-invariance (P1) holds; output equals the serial reference bitwise, or divergence confined to declared near-tie cases; throughput and P99 TBT at concurrency 1/2/4/8/16 measured against **B-2's ≈2.7× ceiling at B=8**; memory split and admission cap (B4) enforced.
Falsifier: if B=8 throughput gain < 1.5×, the packed path is not amortizing weights — measure where the bytes go before continuing.

## 6. Phase P3 — Metal 4.1 int4 + E8M0 (kernel rescue) and the compressed-KV tier

The parity work is done (10/10). The kernel is **7.8× off its own roofline** (B-3). Work:
1. **Occupancy**: GQA group 8 leaves 16-row tiles half empty — pack query rows from multiple KV heads / sequences into full tiles (needs P2's batched decode to supply them).
2. **Serial D loop** → vectorized/staged cooperative loads.
3. Re-run the frozen throughput preregistration as a dated amendment with new arm IDs.
Gate: **M4 ≤ 0.50× B0 chain32 at 32k** with parity still 10/10; stretch ≤0.30×. Falsifier: if ≥0.80× after both fixes, int4 Split-KV stays gated off on this GPU and the result is published as a negative finding.
4. **IsoQuant (3-bit, WHT+SO(4)) as an optional tier**, only if P3.1–P3.3 show the compressed-attention path can reach ≥80 GB/s. Lossy ⇒ preregistered tolerance gate (ΔPPL ≤ 0.002 at 2k, 100% retrieval at 32k) and opt-in; never on the bitwise path.

## 7. Phase P4 — unified MTP/spec loop (G0) and the automaton

- **Unified loop**: one propose → verify → accept → write-back contract; no per-family branches; MTP heads, DFlash2 drafter, retrieval/n-gram proposals from the store all plug in as proposal sources.
- **Automaton** (pure Rust, outside the Metal/MLX critical path): librarian, reranker, speculative proposer; sole objective is prediction-error reduction; **two independent hysteresis governors** (MTP lanes, spec draft max) under shared hard ceilings.
- Credit assignment: proposer receipts (accepted tokens × NLL saved vs baseline proposer, Q32.31), a preregistered exploration share, and periodic withheld-atom ablations to calibrate attribution.
Gates: **T-L1** spec on == spec off bitwise (needs P1); **T-L2** rejected-draft rollback restores KV **and** GDN state bitwise; **T-L3** same contract across two model families; **T-G1** determinism; **T-G2** bounded automaton cost per step, never blocking; **T-G3** governors move independently with hysteresis, no oscillation; **T-G4** automaton-on lowers verified-token NLL and raises accepted length at a preregistered effect size with TBT not worse; **T-G5** region switches leave decision receipts.

## 8. Phase P5 — persistent mind, storage policy, sparse-page scout

- **P5.1 Atom/trajectory store**: embedded SurrealDB, H³×T² native keys, model-agnostic content hashes, MCP clone/sync for pre-warm. Gates **T-P1** zero store calls on the decode path (counter over 1,000 steps), **T-P2** embedded cold start bitwise, **T-P3** clone pre-warm with digest verification and clean rejection of corrupt blocks, **T-P4** store outage mid-run, **T-P5** restart hydration; **T-A1/A2/A3** P0 resolution on mixed tables, no reuse across near-but-different prefixes, cross-model KV refused while atoms are shared.
- **P5.2 Storage policy (RCSP)**: value model V = P(reuse)×C, knapsack eviction under the hard ceiling, leaf-first for KV, recency only as aging. Arms H0 (control) / S0 session-aware / R1 value / R1H value+geometry / ORACLE-leaf headroom. Structure claim needs R1 > S0 > H0; geometry claim needs R1H > R1. Power analysis before the run.
- **P5.3 Sparse-page scout (TPPE/hyperbolic)**: bounded scout selects verified atoms/pages before the main prefill; page ranking by H³ Lorentz distance + α·T² chord with a window; requires a qualified runtime hook, full causal/position/state identity, dense-equivalence quality gates and **actual key-read and timing counters**. RoPE stays; TPPE is page/atom geometry (`log_v1`), not the model's positional encoding.

## 9. Phase P6 — the benchmark battery (paper bar)

**Arms.** Ours (each feature flag state that we claim) vs shipping Apple-silicon engines at matched model and quantization: **llama.cpp (Metal)**, **MLX-LM / mlx_lm.server**, **Ollama**, **LM Studio (MLX runtime)**; plus our own ablations (S1 off, SSD tier off, packed off, spec off, automaton off). Same machine, same prompts, same quantization, interleaved arms, quiet-machine gate incl. GPU-idle.

**Axes.** Context 1k / 8k / 32k / 128k / 262k × concurrency 1 / 2 / 4 / 8 / 16 × workload {single-turn, multi-turn agent trace with tool calls and shared prefixes, long-document QA}.

**Metrics.** TTFT; TBT P50/P99 per request; decode tok/s; prefill tok/s; batch makespan on the agent trace; peak memory; prefix reuse rate; restore-vs-recompute share; accepted draft length; energy proxy only if measured by instrument (never inferred from tokens).

**Quality.** Within our exact arms: bitwise E-ID. For lossy arms: ΔPPL and long-context retrieval at preregistered bounds. Task accuracy unchanged on a fixed suite (reasoning + long-context) at fixed seeds.

**Statistics.** ≥5 interleaved rounds per cell; median with bootstrap 95% CI; report measured noise per gate; a win requires the CI to exclude parity; every number carries a receipt (hashes, seeds, environment record, response IDs where hosted judges are involved).

**Reproducibility.** Scripts in `scripts/bench/`, receipts in `evidence/`, one command per table.

## 10. Phase P7 — paper

Closes the seven weak links: (1) kernel bandwidth (P3 + S1 audit), (2) external baselines (P6), (3) end-to-end and concurrency (P2 + P6), (4) verify path (P1 Detent), (5) hybrid GDN + speculation (P4), (6) generality — second model family and second device class (P2/P4 gates), (7) statistics (P6). Draft only when every claim in the abstract has a receipt; the paper is HELD until then.

## 11. Order and parallelism

Serial on the GPU; Rust-only work runs alongside. Dependencies: P1 → P2 → P3.1 (occupancy needs batched rows); P1 → P4 (lossless verify); P2 → P4 (batch for spec); P5 is independent except P5.3 which needs P2; P6 needs P0–P4 landed; P7 needs P6.

Suggested sequence: **P0 → P1 → P2 → P3 → P4 → P5 → P6 → P7**, with P5.1/P5.2 (Rust/store) overlapped onto P2–P4 GPU phases.
