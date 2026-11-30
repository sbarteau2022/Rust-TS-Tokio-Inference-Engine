---
title: "S1: paged split-K decode attention without per-step K/V copies"
document_type: design
version: 0.2.0
date: 2026-11-29
author: "Claude for Stewart Barteau"
status: "S1 LIVE-MEASURED and the engine default since 2026-11-30 (U-BIT 276/276, E-ID bitwise on 12 prompts, H-S1b PASS 1.42x/3.00x; H-S1a FALSIFIED, kernel efficiency is open work). S1V (section 7) implemented, opt-in: U-V and H-S1V pass, E-V failed as preregistered (bf16 ties, MoE amplification). Approach was owner decision D7."
related_documents:
  - "RT_MASTER_DESIGN_SPEC.md §3.2 S1"
  - "RT_METAL4_SPLITKV_THROUGHPUT_PREREGISTRATION.md (admitted run 20261129T212719Z)"
  - "RT_S1_PAGED_DECODE_PREREGISTRATION.md"
---

# 1. Problem, from admitted evidence

In Arm B (default decode), each full-attention layer does the following on every step (`native/rt/rt_mlx_model_executor.cpp`, roughly lines 653–676 and 512–513):

1. `mx::take`s every context page of its slot.
2. Transposes the gathered pages to `[2, Hkv, nb*P, D]`.
3. Slices to `ctx`.
4. Concatenates the new token's K/V.
5. Runs `mx::fast::scaled_dot_product_attention`.

The admitted run 20261129T212719Z measured this pattern (arm B1) against SDPA on resident K/V (arm B0). B1 cost 2.20×, 2.69× and 2.27× B0 at 8k, 32k and 128k context. At 32k that is about 0.72 ms per full-attention layer per decode step, spent only on copying.

The existing paged alternative, Arm C (`c_paged_decode_`, `RT_MLX_PAGED_METAL=1`), uses one threadgroup per query head with a serial key loop, and reads K/V 8× under GQA. D7 retires it.

# 2. Approach: MLX's own vector decode kernels with paged addressing

MLX already ships tuned decode kernels in `vendor/mlx/include/mlx/backend/metal/kernels/sdpa_vector.h` (MLX 0.32.5):

- `sdpa_vector` (one pass);
- `sdpa_vector_2pass_1` with `sdpa_vector_2pass_2` (split-K, then reduce: the FlashDecoding structure).

The only difference between attending over resident contiguous K/V and over our pages is how the address of key token `i` is computed. S1 ports those kernels as `mx::fast::metal_kernel` custom kernels and changes only that address function:

```
addr_k(i) = i < ctx ? pool + block_table[i / P] * page_floats + slot_base + (0*P + i % P) * Hkv*D + kv_head * D
                    : new_k + (i - ctx) * Hkv*D + kv_head * D        // the L new tokens of this step
addr_v(i) = same with plane 1 and new_v
```

Everything else is kept verbatim: score arithmetic, `fast::exp` online softmax, TK=4 prefetch, the strided key interleave over `blocks`, the pass-2 reduction, and float accumulators.

## 2.1 Why port rather than write a new kernel

If our kernel does the same arithmetic in the same order as the kernel MLX picks for B0, its output is **bitwise equal** to Arm B. That restores the master spec's original S1 gate (bitwise tokens and logits), which is stronger than the D7 tolerance gate. D7's gate remains the floor if bitwise equality cannot be reached (section 5).

## 2.2 Kernel selection mirrors MLX

For bitwise equality the port must pick the same kernel and the same `blocks` as MLX's `eval_gpu` for the same shape. Per MLX main `mlx/backend/metal/scaled_dot_product_attention.cpp`, read 2026-11-29:

**Which kernel**
- 2-pass if:
  - the device architecture string ends in `d` or `s` and N ≥ 1024; or
  - K has fewer heads than Q and N ≥ 4096.
- Otherwise 1-pass.

**`blocks`**, with `n_simds = gqa_factor * L`:
- Architecture `s`: 64. If N > 1024 and n_simds > 4, then by N:
  - N ≤ 8192: 128;
  - N ≤ 32768: 256;
  - N ≤ 65536: 512;
  - otherwise: 1024.
- Architecture `d`: 128.
  - If n_simds ≤ 2 and N > 8192: 256.
  - Else if n_simds ≥ 6: 512 for N in [16384, 65536); 1024 for N ≥ 65536.
- Other architectures: 64 if n_simds ≥ 4, else 32.
- `MLX_SDPA_BLOCKS` overrides the value.

**The `_gqa` variant** applies only for D ∈ {64, 128} at GQA 8, or D = 128 at GQA 12/16. So it never applies to Qwen3.6Cyber (D = 256), but it must be ported for other models, since the design is model-agnostic.

Main may differ from the vendored 0.32.5. The selection is therefore **verified empirically**: the unit gate compares the port with `mx::fast::scaled_dot_product_attention` on the same values, bit for bit. A mismatch means the selection was copied wrongly. Shape and architecture come from discovery and `mx::metal::device_info()`, never hardcoded.

# 3. Scope

- **In scope:** decode and short verify, with query rows L ∈ [1, 8], the range MLX handles with vector kernels (`q.shape(2) <= 8`).
  - L > 1 uses the causal rule of the vector kernels (`use_key = i <= N - L + q_idx`). This serves speculative verify for G0 (drafter block 8 plus the bonus row is 9 rows, so the 9-row case is out of scope and falls back).
- **Out of scope:** L > 8 (MLX switches to its steel kernel), so those steps keep Arm B. Sliding windows, masks and sinks are also out: Qwen3.6Cyber full-attention layers use none. The port rejects them and falls back to Arm B.
- **Varlen.** The kernel already has a batch grid dimension (`tid.y`). Multi-sequence varlen (vllm-metal `cu_seqlens`) is not in S1: MLX's `blocks` depends on each sequence's N, so one grid cannot match per-sequence SDPA bitwise. The block-table and context inputs are laid out per sequence so a varlen follow-up can add a sequence table without changing the address function.
- **K/V writes.** Unchanged: the existing commit path (`slice_update` into the pool after the forward). The current step's K/V enter attention through `new_k` / `new_v`, as Arm C does today.

# 4. Changes

1. `rt_mlx_model_executor.cpp`:
   - add `c_paged_vec1_`, `c_paged_vec2p1_` and `c_paged_vec2p2_` (custom kernels, templated on D, V, TK and GQA);
   - add a selection function `paged_decode_select(arch, N, gqa, L, D)` returning {kind, blocks};
   - remove `c_paged_decode_` (old Arm C).
2. Flag: `RT_MLX_PAGED_METAL=1` selects S1 (opt-in). It becomes the default only after the preregistered gates pass.
3. Step receipts name the attention mode and `blocks`.
4. Tests:
   - `native/rt/tests/test_paged_decode.cpp`: bitwise against SDPA, ctx sweep, page-order permutation, L ∈ {1..8}, non-contiguous pages;
   - plus the existing suite.
5. README and NEXT_STEPS updated; the master spec S1 row is updated when gated.

# 5. Gates (frozen in `RT_S1_PAGED_DECODE_PREREGISTRATION.md`)

- **U-BIT (unit):** port output equals `mx::fast::scaled_dot_product_attention` on gathered contiguous K/V, bit for bit:
  - for every ctx in {1, 15, 16, 17, 1023, 1024, 4095, 4096, 8192, 8193, 32768, 131072};
  - for L ∈ {1, 2, 8};
  - with shuffled page placement.
- **E-ID (engine):** greedy tokens and final logits on the frozen prompts are bitwise equal to Arm B.
  - If E-ID fails while U-BIT passes, the cause is root-caused before anything else.
  - The D7 floor (identical greedy tokens and logit NRMSE ≤ 2e-3) applies only through a dated amendment that states the reason.
- **T (throughput):** per-layer attention time and step time against Arm B at ctx {2048, 8192, 32768, 131072}, measured on AC power with the environment gate.
  - Hypothesis H-S1: S1 per-layer attention median ≤ 1.10 × B0 (resident SDPA) at every ctx ≥ 8192.
  - S1 decode step median < Arm B decode step median at every ctx ≥ 8192.

# 6. Risks

- **Selection drift between MLX versions.** Mitigation: U-BIT runs in CI with the vendored MLX. An MLX bump re-runs it.
- **Paged address arithmetic costs ALU per token.** Mitigation: hoist page lookup per 16-token run (P = page_tokens). Measured in T.
- **Bitwise equality may be blocked by an MLX detail** not visible in the header (for example a function constant). Mitigation: U-BIT finds it immediately. The D7 floor exists for that case, through an amendment only.


# 7. S1V: paged verify for 5–16 query rows (version 0.2.0, 2026-11-29)

**Problem.** S1 covers decode and short verify only where MLX itself uses its vector kernels (L ≤ 8 and L·gqa ≤ 32). On Qwen3.6Cyber (gqa 8) that is L ≤ 4. Speculative verify with the DFlash2 drafter needs L = 9 (8 drafts plus the bonus row).

For 5 ≤ L ≤ 16 the engine keeps Arm B: it gathers the pages and concatenates them, then MLX runs unfused attention (materialised scores, softmax, matmul). So verify steps still pay the per-step K/V copy that S1 removed for decode.

**Approach.** Split the L query rows into consecutive groups of at most g = min(8, ⌊32 / gqa⌋) rows: 4 rows for gqa 8, so L = 9 becomes groups [0,4), [4,8), [8,9).

Group [r0, r1) is the sub-problem "rows r0..r1−1 attend causally to keys [0, ctx + r1)". This is the same problem MLX would solve with its vector kernel if asked for exactly those rows. S1V runs it with the S1 paged kernel:
- new-token stride n_new = r1;
- N = ctx + r1;
- kernel and `blocks` chosen by the S1 selector for (N, L = r1 − r0).

The group outputs are concatenated in row order. Each group reads the context K/V once, so a verify step reads it ⌈L/g⌉ times (3 times for L = 9), with no gather or concatenate.

**Kernel change.** The S1 kernels already take the query-row count from the grid. The new-token stride (meta[6]) becomes `n_new`, which is the key count beyond `ctx`, and `N = ctx + n_new`. For S1 calls n_new = L, so the S1 arithmetic is unchanged and U-BIT is re-run to show it.

**Exactness.**
- Each group's output is bitwise equal to `mx::fast::scaled_dot_product_attention` on that group's sub-problem laid out contiguously. This is the same claim as U-BIT, applied per group.
- S1V is *not* bitwise equal to Arm B for 5 ≤ L ≤ 16, because MLX's unfused path rounds the materialised scores differently. That is the D7 floor case: identical greedy tokens plus final-logit NRMSE ≤ 2e-3, preregistered as amendment A2 with the new arm ID S1V.

**Selection.** S1V is opt-in through `RT_MLX_PAGED_VERIFY=1` (together with `RT_MLX_PAGED_METAL=1`). It applies only where S1 is unsupported and 5 ≤ L ≤ 16, so S1's frozen behaviour does not change.

**Out of scope.** Prefill chunks (L > 16, MLX steel or NAX attention) keep the gather path. The kernel-level harness sizes their copy share as an exploratory measurement.
