---
title: "Preregistration: S1 paged split-K decode attention"
document_type: preregistration
version: 1.0.0
date: 2026-11-29
status: "FROZEN on commit. Changes only by dated amendment with new arm IDs."
design: RT_S1_PAGED_DECODE_DESIGN.md 0.1.0
---

# Question

Does decode attention that reads the paged K/V pool directly through the block table (S1, the paged port of MLX's vector SDPA kernels) give outputs bitwise equal to Arm B, while removing Arm B's per-step gather-and-concatenate cost?

# Fixed setup

- **Hardware and software:** Apple M5 Pro 48 GB, macOS 27.2.1, MLX 0.32.5 (vendored), branch `rt-v3-metal41-splitkv`. The commit is recorded in each receipt.
- **Model:** `~/models/Qwen3.6Cyber`.
  - Shape is read at discovery: 16 query heads, 2 KV heads, head_dim 256, full-attention layers as listed in its config.
  - The device architecture string comes from `mx::metal::device_info()` and is recorded.
- **Environment gate:** the same as `RT_METAL4_SPLITKV_THROUGHPUT_PREREGISTRATION.md`. A run that fails it is ENV-INVALID and is never reported as a result:
  - AC power;
  - 1-minute load average < 3.0;
  - no process above 50% CPU, checked at start and end.

# Prompt sets (real text; hashes recorded before any S1 code runs)

- **Short:** P1–P8 from `evidence/rt-moe-e2e/prompts.json` (sha256 `4072048e…2a62`), and P5x5 and P5x20 from `evidence/rt-v3/prompts_v3.json` (sha256 `2b030ca9…7028`).
- **Long:** LC8k and LC32k, built once and written to `evidence/rt-s1/prompts_long.json` with their sha256 before any S1 run.
  - Source: the extracted text of the public preprint `2607.05147-DSpark.pdf` in the research vault (pdftotext, UTF-8).
  - Tokenized with the model's tokenizer and truncated to exactly 8192 and 32768 tokens. If the text is too short, it is concatenated with the next public vault preprints in alphabetical filename order until the length is reached.

# Arms

| ID | Selection | Attention path |
|---|---|---|
| B | default | Arm B: `mx::take` gather, transpose, concatenate, `mx::fast::scaled_dot_product_attention` |
| S1 | `RT_MLX_PAGED_METAL=1` | Paged port of `sdpa_vector` / `sdpa_vector_2pass_1` + `_2`, with kernel and `blocks` selected as MLX does |

Old Arm C (`c_paged_decode_`) is removed in the same change (owner decision D7) and is not measured.

# Gates

**U-BIT (unit; COMPONENT-TESTED level).** `native/rt/tests/test_paged_decode.cpp`.
- Compare S1's kernel output with `mx::fast::scaled_dot_product_attention` on the same values, laid out contiguously. They must be bitwise equal at every point of this grid:
  - ctx ∈ {1, 15, 16, 17, 1023, 1024, 4095, 4096, 8192, 8193, 32768, 131072};
  - L ∈ {1, 2, 8};
  - page placement: identity, reversed, and seeded shuffle.
- **Data.** The bitwise check is exact whatever the values, so it is a unit test, not a benchmark:
  - required: real K/V and Q captured from one Qwen3.6Cyber prefill of LC8k (layer 3, first full-attention slot);
  - additionally: seeded values for the ctx points beyond the capture, as unit scaffolding.
- **Fail:** any bit differs.

**E-ID (engine; LIVE-MEASURED).**
- Run greedily on all prompts: prefill, then 32 decode tokens (short set) or 16 (long set), in a fresh engine per arm.
- **Pass:** for every prompt, every generated token and the final-row logits of every step are bitwise equal between B and S1.
- **Fail:** any difference. This is root-caused before any other S1 work.
- The D7 floor (identical greedy tokens and final-logit NRMSE ≤ 2e-3) can replace this gate only through a dated amendment that names the root-caused reason.

**T (throughput; LIVE-MEASURED).**
- **Kernel level.** Extend the Split-KV bench harness with arm S1K: the S1 kernel on a pool with shuffled pages, at shape Hq16 / Hkv2 / D256 / L1, modes single and chain32. The method is identical to the frozen Split-KV preregistration (same warmup, rounds and sample counts). Arms B0 and B1 are run alongside S1K in the same process.
- **Engine level.** Decode step wall time from `RT_MLX_PROFILE=1` on LC8k and LC32k: 16 decode steps × 5 repeats per arm, arm order alternated, median and p10/p90.
- **H-S1a:** S1K chain32 median ≤ 1.10 × B0 chain32 median at every ctx ≥ 8192. Falsified if it exceeds that at any such ctx.
- **H-S1b:** S1 decode-step median < B decode-step median on LC8k and on LC32k. Falsified if S1 is not lower on either.

# Decision rule

S1 becomes the engine default only if U-BIT, E-ID and H-S1b all pass. If H-S1a fails but H-S1b passes, S1 still becomes the default, and the kernel-level gap is recorded as open work.

# Known limits stated up front

- Steps with L > 8 (for example a 9-row verify) keep Arm B in S1.
- No varlen batching in S1.
- Only the MLX version vendored here is covered. An MLX bump requires re-running U-BIT.

# Changelog

1.0.0 — 2026-11-29 — Frozen before any S1 code was written. The admitted evidence for the problem is run 20261129T212719Z.

# Amendment A1 — 2026-11-29: wait for a quiet machine before each process (owner-approved)

Reason: attempt 20261129T223307Z (ledger only, INCOMPLETE + ENV-INVALID) crossed the load gate once
(loadavg1 3.01) while its 20 model processes ran back to back. A crash-looping LaunchAgent
(`com.stewartbarteau.qwen36-8001`, now unloaded by the owner) was also running then.

Change (procedure only, gate T engine level): before each process starts, the harness polls every 10 s
until the environment gate holds, up to 600 s. The run then starts and the gate is checked and recorded at
start and end exactly as frozen. If the wait cap is reached the start check is recorded as failing and the
run is ENV-INVALID.

Unchanged: the gate thresholds (AC power, 1-minute load average < 3.0, no process above 50% CPU), the
arms, the prompts, 16 decode steps x 5 repeats per arm, alternated arm order, the statistics, H-S1a and
H-S1b. The wait time before each process is written to the receipt.


# Amendment A2 — 2026-11-29: new arm S1V (paged verify, 5–16 query rows), owner-directed

The owner directed that the KV kernel work be finished, benchmarked and proved today. S1's frozen scope (L ≤ 8 and L·gqa ≤ 32) leaves speculative verify (L = 9 for the DFlash2 drafter) on the gather path. This amendment adds a new arm. **It changes nothing in S1's arms, gates or decision rule.**

**Arm S1V** (`RT_MLX_PAGED_METAL=1 RT_MLX_PAGED_VERIFY=1`) runs verify steps with 5 ≤ L ≤ 16 as causal row groups of at most ⌊32/gqa⌋ rows, through the S1 paged kernel. It is specified in design §7 (version 0.2.0). All other steps behave exactly as in S1.

**Gates for S1V:**
- **U-V (unit).**
  - Each row group's output must be bitwise equal to `mx::fast::scaled_dot_product_attention` on that group's contiguous sub-problem. The grid is ctx ∈ {15, 1023, 4096, 8193, 32768}, L ∈ {5, 8, 9, 16}, with shuffled pages.
  - The full S1V output against MLX SDPA on the full L-row problem is reported as NRMSE, with no bound at unit level.
  - U-BIT (S1) is re-run after the kernel change and must still pass 276/276.
- **E-V (engine; LIVE-MEASURED).**
  - Prompts: P5, P5x20, LC8k, LC32k.
  - Drafts are taken from arm B's frozen greedy trace in `evidence/rt-s1/B_short` and `evidence/rt-s1/B_long`. Scenario *accept* uses the next D trace tokens. Scenario *reject* uses the same tokens with draft index 2 replaced by token id 0, or by 1 when the trace token is 0.
  - D ∈ {4, 8} (L = 5 and 9), with fresh engines per arm. Each scenario runs up to 4 verify steps, or as many as the reference trace supplies drafts for. Drafts are indexed by position in the reference sequence, so both arms receive identical drafts.
  - Pass: for every step, arms B and S1V produce identical tokens and identical `accepted_drafts`, and the final-row logits' NRMSE (B as reference) is ≤ 2e-3.
- **T-V (timing; LIVE-MEASURED, environment gate plus A1).**
  - Verify step wall time at D = 8 on LC8k and LC32k: 16 verify steps × 5 repeats per arm, arm order alternated across processes.
  - Timing drafts are 8 copies of the step's query token. That is deterministic and identical in both arms, and it usually rejects at index 0, so every step pays the same GDN rollback in both arms. Step time is the sum of the RT_PROFILE phases.
  - **H-S1V:** S1V median < B median on both prompts. Falsified if S1V is not lower on either.

**Decision rule.** S1V is enabled by default for verify steps only if U-V, E-V and H-S1V all pass. Otherwise it stays opt-in and the result is recorded.
