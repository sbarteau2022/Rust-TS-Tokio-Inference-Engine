# RT master TODO — autonomous run, 2026-11-29

Governing document for the overnight agentic run. Supersedes `RT_COMPLETION_PLAN.md` as the task list; that document keeps the derivations. Owner rules in force: **math decides hard questions**; the bar is **competing with and often beating shipping engines** on a battery strong enough for an arXiv systems paper; subagents are **Sonnet at medium effort**; the coordinator governs gates, decomposes tasks and runs benchmarks.

## Operating protocol (coordinator)

1. **Author ≠ reviewer.** Every implementation cycle has an author agent and a separate reviewer agent. No agent reviews its own candidate. The coordinator arbitrates and merges.
2. **Bound first.** A cycle opens by writing its closed-form bound (bytes moved, roofline, Amdahl share, acceptance algebra). If the bound forbids the target, the cycle is not run and the bound is recorded as the result.
3. **Paired timing.** Candidate vs committed baseline, built side by side, interleaved, ratio metric, quiet machine including GPU idle. Never an absolute bar from another session.
4. **Exactness.** Any arm claiming exactness is gated bitwise (E-ID / U-BIT). Lossy arms need a preregistered tolerance gate and stay opt-in.
5. **Serial GPU.** One GPU campaign at a time; Rust/store campaigns run alongside. Lock: `/tmp/rt-gpu.lock`.
6. **Commit as you go.** Each kept cycle is committed on its branch and merged to `main` once reviewed and green. Receipts under `evidence/`.
7. **Two strikes** (two cycles with no kept gain) stops a campaign for an owner report.

## Phases

### M0 — close B2 owned hot path  [GPU] [in flight]
- C2 (graph-node/CPU cut) reviewed and approved; merge when gates are green.
- **C3 killed by bound**: ceiling is the remaining 0.48 ms writeback (~4% of a step) minus an added cast pass, and `gated_delta_update` returns f32, so adopting the kernel output as storage breaks the bf16 rounding identity E-ID depends on.
- Exit: C2 on `main`, B2 closed, `host_row` test + resident-array guard in place.

### M1 — invariance foundation  [GPU]
Kernel-selection mirror for quantized matmul and SDPA (Rust/C++ decides the effective row count and pins the kernel per governor band; pre-warmed variants per band), plus row-invariant kernels for the decode/verify bands (L ≤ 32).
- Gates **T-K1..K5** (selection receipts a function of (band, request); per-band bitwise identity across batch mixes; row r of an M-row call == that row alone for M ∈ 1..32; zero JIT compiles in a 1,000-step replay; per-band cost budget).
- Then **T-V1..V3**: verify ≡ decode bitwise per layer for L ∈ 1..16 at 1k/8k/32k; engine E-V upgraded from tolerance to bitwise; invariant verify still beats L decode steps at the measured acceptance rate.
- Unlocks M2 (packed forward can't be exact without it) and M4 (lossless speculation).

### M2 — packed ragged forward + batched paged decode  [GPU]
One `[ΣL, d]` pass per layer for projections/MoE/norms via `cu_seqlens`; attention and GDN per sequence; batched S1 decode with per-sequence block tables in one launch; serial executor kept as the bitwise reference behind a flag.
- **Bound**: at B=8, 32k contexts — weights 1.7 GB + KV 5.4 GB per step ⇒ ≈4.4 ms/token vs 11.9 single-stream ⇒ **≈2.7× throughput ceiling** (≈3.5× with 4× KV compression).
- Gates: bitwise vs serial reference; throughput and P99 TBT at concurrency 1/2/4/8/16; memory split and admission cap enforced.
- Falsifier: B=8 gain < 1.5× ⇒ weights are not amortizing; measure byte flow before continuing.

### M3 — Metal 4.1 int4 + E8M0 kernel rescue  [GPU]
Parity is already 10/10; throughput was **falsified** (889 µs vs B0's 428 at 32k; 20–33 GB/s against B0's 157 ⇒ **1/7.8 of its own roofline**).
- Fix occupancy (GQA group 8 leaves 16-row tiles half empty — pack rows from several KV heads/sequences, which M2 supplies) and the serial D loop.
- **Bound**: 3.76× fewer bytes ⇒ 113 µs at B0's bandwidth ⇒ 0.26× B0.
- Gate: **≤0.50× B0 chain32 at 32k**, parity still 10/10; stretch ≤0.30×. Falsifier: ≥0.80× after both fixes ⇒ stays gated off, published as a negative result.
- Optional **IsoQuant 3-bit tier** only if the compressed path clears 80 GB/s; lossy ⇒ ΔPPL ≤ 0.002 at 2k and 100% retrieval at 32k, opt-in.

### M4 — unified MTP/spec loop + automaton  [GPU + Rust]
One propose → verify → accept → write-back contract; MTP heads, DFlash2 drafter, retrieval/n-gram proposals from the store all plug in as sources. Pure-Rust automaton off the critical path acts as librarian, reranker and speculative proposer.
- **Two independent governors** (MTP lanes, spec draft max), each with its own hysteresis band and cool-down, under shared hard ceilings.
- **Reward is tied to coherent output that solves the task**, not raw acceptance: accepted tokens × NLL saved, gated on task-level success on the trace, then **token-confidence rerank** feeds back into proposal ranking.
- Gates **T-L1..L3** (spec on == spec off bitwise; rejected-draft rollback restores KV *and* GDN state bitwise; one contract across two model families) and **T-G1..G5** (determinism; bounded, non-blocking automaton cost; governors move independently without oscillation; automaton-on lowers verified NLL and raises accepted length at a preregistered effect size; region switches leave receipts).
- **Owner branch to integrate**: the prediction function and operator arrive on their own branch; review and integrate here, do not reimplement.

### M5 — continuous dynamic-size batching within a tolerance band  [Rust + GPU] (needs M2, M4)
Batch size floats inside a band whose bounds come from the measured joint optimum of throughput and acceptance rate under the unified loop, with hysteresis and a hard ceiling; the superpage governor's contract applies unchanged (base page P0 fixed, superpage allocator-only).
- Gate: measured throughput ≥ the best fixed batch size across the trace mix, P99 TBT guard, no oscillation.

### M6 — persistent HyperCoreLM / globalmind.surreal  [Rust]
Embedded SurrealDB; `globalmind.surreal` is the model-agnostic multimodel mind (atoms + trajectories) with the nested KV tensor cache; HyperCore is its own instance; MCP clone/sync for pre-warm.
- **Storage policy = typed recurrent symplectic IR DAG.** Radius encodes reuse probability: highest-probability reuse sits nearest the origin, lowest drifts to the horizon, and placement is maintained by dynamic block shuffling rather than a static index.
- **Eviction formalized and implemented**: value V = P(reuse | typed DAG edges, utility signals) × C(recompute), knapsack under the hard ceiling, leaf-first for KV (evicting an interior node orphans its subtree), recency only as an aging tie-break. Arms H0 control / S0 session-aware / R1 value / R1H value+geometry / ORACLE headroom; structure claim needs R1 > S0 > H0, geometry claim needs R1H > R1; power analysis first.
- **Prefix-cache policy wired to SSD paging** (B1 tier): spill when expected reuse × restore cost < recompute cost (measured: 104 ms restore vs 14.5–30 s recompute).
- Gates **T-P1..P5** (zero store calls on the decode path; embedded cold start bitwise; clone pre-warm with digest verification and clean rejection; store outage mid-run; restart hydration) and **T-A1..A3** (P0 resolution on mixed tables; no reuse across near-but-different prefixes; cross-model KV refused while atoms are shared).

### M7 — active inference / FEP as a first-class forward-pass policy  [Rust] (needs M6)
Typed beliefs, actions, preferences, posterior update, objective terms with units, calibration, stopping rules, decision receipts; Q32.31 fixed point. Frozen arms **F0 cost-only** vs **F1 policy**. Never infer physical energy or entropy from token counts.
- Gate: F1 beats F0 on task success per unit cost at a preregistered effect size, with determinism and bounded per-step cost.

### M8 — attention economics + toroidal positional phase encoding  [Rust + GPU]
TPPE as page/atom geometry (`log_v1`, which passes 2M positions; `linear_log_v1` stops at 624) with RoPE retained in the model; bounded scout selects verified atoms before the **main** prefill and never decides before all computation; sparse page attention requires a qualified runtime hook, full causal/position/state identity, dense-equivalence quality gates and **actual key-read and timing counters**. Count all scout, retrieval, prefill, decode, tool, cache and retry costs.

### M9 — multi-model generality  [GPU]
The engine must run, with the same contracts and gates: **hybrid GDN MoE** (Qwen3.6), **Mamba2** (Nemotron Cascade, Nemotron 3 Nano Omni, Nemotron Lightning), **Inkling2Mini looped transformer**, **Qwen3.8 dense 27B**, **Gemma4-31B**. Discover tokenizer, layer types, K/V layout and position scheme at load; no hardcoded seat.
- Gate: E-ID bitwise per model against its own reference path; one scheduler and one loop contract across all of them.

### M10 — benchmark battery + external baselines
Arms: ours (per claimed flag state) vs **llama.cpp (Metal)**, **MLX-LM / mlx_lm.server**, **Ollama**, **LM Studio (MLX)**, plus our own ablations. Matched model, quantization, prompts, machine, quiet environment, interleaved.
Axes: context 1k/8k/32k/128k/262k × concurrency 1/2/4/8/16 × {single-turn, agent trace with tool calls and shared prefixes, long-document QA}.
Metrics: TTFT, TBT P50/P99, decode tok/s, prefill tok/s, batch makespan, peak memory, prefix reuse, restore-vs-recompute share, accepted draft length.
Statistics: ≥5 interleaved rounds per cell, median with bootstrap 95% CI, a win requires the CI to exclude parity, every number carries a receipt.

### M11 — full fine-tune + throughput optimization (after end-to-end works)
Once M0–M9 are green end to end: full fine-tune, then re-optimize throughput against the tuned weights and re-run M10.

### M12 — paper
Closes the seven weak links: kernel bandwidth (M3 + S1 audit), external baselines (M10), end-to-end and concurrency (M2/M5/M10), verify path (M1), hybrid GDN + speculation (M4), generality (M9), statistics (M10). Held until every abstract claim has a receipt.

### M13 — stretch: toroidal isotropic transformer
Replaces softmax attention; builds only what the task requires and is compiled at inference time over the static weights. Attempt only after M10 is green; owner will walk through the design if the run reaches it.

## Dependency order

`M0 → M1 → M2 → M3 → M4 → M5 → M10` on the GPU track; `M6 → M7 → M8` on the Rust/store track, overlapped; `M9` interleaved as each model is brought up; `M11 → M12`; `M13` stretch.
