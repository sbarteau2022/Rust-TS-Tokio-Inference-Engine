---
title: "rt ABI v3 implementation: profile protocol and gates T1–T7"
document_type: "preregistration"
version: "1.0.0"
date: "2026-11-27"
author: "Claude for Stewart Barteau"
status: "Section 2 frozen before any live run (scripts/prereg_freeze.py, evidence/rt-v3/FREEZE.json); amendments append with new arm IDs."
related_documents: ["RT_ABI_V3_DESIGN.md", "RT_MOE_E2E_DESIGN.md"]
---

# 1. Arms

| Arm | Build |
|---|---|
| B0 | M1.1 as of 2026-11-27 (host-copy executor, worst-case reservation, ABI v2) |
| M2 | B0 + resident pools (design §3.1, §3.3) |
| M3 | M2 + lazy page assignment with recompute preemption (§3.2) |
| M4 | M3 + ABI v3 feature store, embed spans, injection table (§4) |

Checkpoint `~/models/Qwen3.6Cyber`; prompts and ids from `evidence/rt-moe-e2e/prompts.json` (ids SHA-256 `77471bd9…12c9`); `P5x5` = P5 repeated five times joined by `\n\n` (tokenized once by `rt_v3_gates baseline`, ids written to evidence and then fixed); page_tokens 16; deterministic mode; greedy unless stated.

# 2. Protocol and gates (frozen)

**P0 profile (B0, report only, no threshold).** Opt-in executor timers (`RT_MLX_PROFILE=1`), per decode step of one sequence: host gather of past K/V, host read of recurrent state, graph build, `mx::eval` + `synchronize` wall time (a GPU-bound proxy; MLX exposes no Metal timestamps here), write-back of new K/V and state, logits copy and sampling. 16 decode steps after prefills of P5 (≈ 200 tokens), P5x5 (≈ 1000) and P5x5 repeated four times (≈ 4000); report medians. Host bytes copied per step reported alongside.

**T5 resident pools (M2 vs B0).**
(a) For the trace set {P1, P5, P5x5} (one plan per step holding the three sequences: prefill then 16 greedy decode steps, final-row logits emitted), every step's tokens, every step's receipt and the final logits are bitwise-identical between M2 and the B0 trace recorded before any M2 code exists.
(b) Host bytes read per decode step for past K/V and recurrent state are 0, and total host bytes copied per decode step are equal at contexts ≈ 200 and ≈ 1000 (independent of context).
(c) G7 suites green (native ASan, native MLX, `cargo test rt::` with `rt-engine` and with `rt-engine rt-mlx`).

**T6 lazy assignment (M3).**
(a) Unit (reference executor): a pool small enough that at least one preemption occurs (asserted); every request's tokens equal its tokens in an unpressured run, greedy and seeded; `check_conservation` passes after every step; a running sequence never holds more own pages than `pages_needed(computed, next query)`; admission never reserves pages for `max_new_tokens`.
(b) Real model: three concurrent greedy requests (P1, P3, P5; 48 tokens) in a pool sized to force at least one preemption are token-identical to the same requests in an unpressured pool.
(c) Existing scheduler tests and engine gates green. Tests that assert the old worst-case policy are rewritten to the lazy policy and listed in the evidence; no other test is changed.

**T1 embedding equivalence (M4).** For P1–P8, the model's own dequantized embedding rows written to a feature slot and fed as one span covering the whole prompt give bitwise-identical tokens (prefill + 16 decode), final logits and receipts to feeding the token ids.
**T2 inert injection (M4).** A level of zeros injected after layers 0, 3 and 19 over the first `min(L, 4)` prompt rows is bitwise-identical to no injection, P1–P8.
**T3 known injection (M4 vs mlx-lm hooked reference R1h).** Level `v[j] = 0.05·sin(0.37·(j+1))`, j over hidden, added to the residual stream after layers 3 and 19 over the first `min(L, 4)` prompt rows. R1h = R1 (mlx-lm 0.32.2, float32) with the same addition patched into those decoder layers. Pass: top-1 identical on P1–P8 and 32 greedy tokens identical, except a divergence where R1h's top-2 margin < 1e-2, allowed on at most one prompt. (No logit-NRMSE bound: RT_MOE_E2E_DESIGN.md F1.)
**T4 cache identity (M4).** A request whose span digest equals a cached request's hits every block of the shared prefix; with one span row changed it hits only the blocks before the span's first block. Unit test plus one real-model run.
**T7 durability (M4).** On the real model with a throwaway in-memory SurrealDB on a free port (never `:8000`): cached blocks and boundary snapshots written, the engine restarted, ≥ 1 block adopted, and the warm request is token-identical to a cold run.

Every arm also re-runs G7. A red suite stops everything downstream. Failed and partial runs go to the ledger below; only complete passing runs are admitted.

# 3. Ledger

**2026-11-27, B0, before any M2 code.** G7 green (native 8/8, MLX 1/1, `cargo test rt::` 126/126 in both feature sets); freeze check `ok`. Prompt ids fixed: P5x5 1004 tokens, P5x20 4019 tokens (`prompts_v3.json`, SHA-256 `f2fc7167…5e6c`). T5a reference trace recorded: `evidence/rt-v3/b0/` (17 steps, final logits SHA-256 P1 `5c45f826…`, P5 `fe5e18c6…`, P5x5 `f85ba639…`).

**P0 (B0, report only; `p0_profile_b0.json`)**, medians of 16 single-sequence decode steps:

| Prompt tokens | gather K/V | read state | graph build | eval + sync | write-back | sample | total | host bytes in / out |
|---|---|---|---|---|---|---|---|---|
| 200 | 0.40 ms | 1.07 | 0.77 | 11.82 | 1.08 | 0.41 | 15.55 ms | 82.9 MB / 66.9 MB |
| 1004 | 2.03 | 1.11 | 0.85 | 12.62 | 1.10 | 0.41 | 18.11 | 148.7 / 66.9 |
| 4019 | 9.29 | 1.47 | 1.08 | 14.69 | 1.20 | 0.43 | 28.15 | 395.7 / 66.9 |

Reading: host K/V gather grows linearly with context (33 % of the step at 4019 tokens); MLX graph build is ≈ 1 ms (≈ 4–5 %), so per-step graph construction is not the dominant cost on this path; eval (GPU-bound proxy) dominates at short context. Host bytes out are already independent of context (new K/V rows, recurrent state, logits).
