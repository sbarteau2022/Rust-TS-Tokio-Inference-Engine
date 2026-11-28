---
title: "rt ABI v3: embedding inputs, feature buffers, layer injections, resident pools, lazy page assignment"
document_type: "design"
version: "0.1.0"
date: "2026-11-27"
author: "Claude for Stewart Barteau"
status: "PROPOSED. Design for owner review; nothing here is implemented. Gates are preregistered separately before any live run."
related_documents: ["RT_ABI_V2_DESIGN.md", "RT_MOE_E2E_DESIGN.md", "RT_UNIFIED_RUNTIME_DESIGN.md", "RT_SCHEDULER_DESIGN.md", "RT_STORES_INTEGRATION_DESIGN.md"]
---

# 0. Owner decisions (2026-11-27)

1. "We may need to retire v2 and start over, unless this is fixable": (a) the ABI has no embedding-input path or vision-feature cache handle; (b) `rt_abi.h` must handle continuous embeddings while adapting to the intermediate-layer injections of current VLM policy.
2. Text only for now; proving the design on text lays the ground for vision and ViT buffers.
3. Memory model (option 3, staged): the physical PagePool is pre-allocated and resident on the GPU; `SchedulerCore` page **assignment** stays lazy per generated block, never a worst-case `max_new_tokens` reservation. Persistent like the SurrealDB tier. MLX forward now; `core_lm`'s Metal kernels are ablated against it later under a preregistration.

# 1. Verdict: revise, do not retire

What fails the owner's points is the plan and pool interface, not the machinery behind it. Kept as is: `SchedulerCore` (deterministic state machine, prefix cache, recurrent snapshots), the plan validator, generation-tagged pools, receipts, the SurrealDB KV tier, discovery, and the real-weight MoE forward (`rt_mlx_model_executor.cpp`). Changed: the ABI (version 3, because `rt_step_plan` has no spare field and is size-pinned at 72 bytes), the pools' storage, and the scheduler's assignment policy.

# 2. Starting point (as built, read 2026-11-27)

| Item | Today | Problem |
|---|---|---|
| Sequence input | `rt_step_plan.tokens` only | no continuous rows |
| Handles | `rt_page_ref`, `rt_snapshot_ref`, `rt_host_ref` | no feature handle |
| Injections | none | no per-layer feature add |
| Page storage | host `float` arrays in `PagePool` | MLX executor copies all past K/V and 63 MiB of state host↔GPU every step; warm decode measured ≈ 33–35 tok/s (RT_MOE_E2E_DESIGN.md correction); the share of step time spent copying is not yet measured |
| Page assignment | `scheduler.rs:11` "FCFS admission with worst-case page reservation (never needs preemption)"; `admit()` reserves prompt + `max_new_tokens` pages | contradicts the owner's lazy-assignment rule; wastes the pool |
| Driver | `alloc_pages(cfg.page_count)` once at spawn (whole pool) | fine: that is the pre-allocated physical pool |

# 3. Memory model

## 3.1 Resident pools (physical, eager)

- `PagePool`, `SnapshotStore` and the new `FeatureStore` hold their storage on the device: one MLX array (or `MTLBuffer`, `StorageModeShared`) per pool, sized at `rt_engine_create`, never resized. Generation-tagged refs and pin counts stay exactly as today.
- The executor reads and writes K/V, recurrent state and features in place on the GPU: gathers by page index for attention, `slice_update` for writes. No per-step host copy. Wanted effect: per-step host traffic O(1) instead of O(context); measured, never assumed.
- Host access stays for the existing `rt_page_read/write`, `rt_snapshot_read/write` (SurrealDB persistence and restart) and spill/restore, as explicit copies outside the step path.
- Dtype per pool from `rt_model_desc.dtype` / a new `feature_dtype`; f32 first (bitwise gates), then f16/bf16 under their own gates (RC5).

## 3.2 Lazy assignment (scheduler)

- Admission needs only the prompt's pages that are not prefix hits, plus 2 snapshots (hybrid) and the feature slots its spans reference; no `max_new_tokens` term.
- A decode step takes a page from the free list only when the sequence's next token starts a new block.
- When the free list is empty at that moment: (1) evict refcount-0 cached blocks through the `PagePolicy` (as today); (2) if still empty, **preempt** the most recently admitted running sequence by recompute: free its pages and snapshots and requeue it at the head with prompt + generated tokens. Determinism holds because the choice is a pure function of ordered scheduler state, and seeded sampling already uses `derive_seed(seed, request_id, generated_index)`, which is independent of batching and of preemption. Swap-out to the host tier or SurrealDB instead of recompute is a later arm, gated separately.
- Admission keeps a watermark (`reserve_pages`, configurable) so a burst of admissions cannot force immediate preemption.

## 3.3 Execution plane (owner input 2026-11-27, checked)

- **Persistent LLM side:** weights, PagePool, SnapshotStore, FeatureStore and an LLM activation arena sized to `token_budget` are allocated at `rt_engine_create_weighted` and kept. **Transient vision side:** ViT scratch is allocated per image encode and released once its feature slot is written, so high-resolution vision buffers never sit idle in unified memory during text decode.
- **Attention:** `rt_paged_attention.metal` already takes `cu_seqlens`, `context_len`, `block_offset` and `block_table` as device buffers over the whole pool (checked, lines 57–65), so one pipeline serves any context length. It is the f32 oracle-mode kernel (11/11 GPU gates); its speed is unmeasured and the `simdgroup` fast mode is not built.
- **Graph overhead:** M1 builds an eager MLX graph per sequence per step and uses no `mx::compile`, so it has no compile-cache misses. Its graph-build cost per step is unmeasured. The legacy native path's compiled caches are capped (90 / 1024 entries) and `native_http.rs:482` logs their misses.
- **Shape buckets (e.g. `total_q` padded to 1, 2, 4 … 512) with compiled MLX graphs: a catch.** Padded rows must be masked out of K/V writes, gated-delta state and conv state (MoE padding only wastes compute). More important: a bucket changes kernel shapes, hence float32 summation order, and F1 showed that order alone flips top-8 routing near-ties. Batching sequences into shared buckets would therefore make a request's tokens depend on what it was batched with, breaking G3/G4-style guarantees. Rule: `RT_MODE_DETERMINISTIC` keeps batch-invariant execution (each sequence's shapes depend only on itself); shared buckets are allowed only in `RT_MODE_FAST`, and the engine must say so in its caps.
- **Pure Metal everywhere** (no MLX) would mean owning RMSNorm, RoPE/M-RoPE, quantized GEMV and tiled prefill GEMM, SwiGLU, MoE top-k/scatter, gated delta and Mamba2 kernels. That is the staged `core_lm` ablation, not the first step.
- **Source check:** the 16.2× (15.5 → 0.96 s/token) cited for `core_lm` (housepapers paper 1, appendix 1.d) was measured from a **CPU fallback** caused by a BF16 scale-dtype mismatch to the Metal GPU path; it is not evidence about persistent buffers vs MLX's lazy graph. 0.96 s/token is also slower than M1's measured warm decode.

## 3.4 Durability

Resident pools are the working copy; the SurrealDB KV tier (stores slice 1) stays the durable copy for cached blocks and boundary snapshots, written behind and adopted on restart. Feature buffers get the same treatment once they exist (`rt_feature_read/write`, a `transformer_feature_page` row), keyed by content digest.

# 4. ABI v3 additions (`RT_ABI_VERSION 3u`)

```c
typedef struct rt_feature_ref { uint32_t index; uint32_t generation; } rt_feature_ref;   /* 8 */

/* Continuous input rows for part of one sequence's query this step. */
typedef struct rt_embed_span {
    uint32_t query_offset;   /* first query row, 0-based within this step's query */
    uint32_t rows;           /* rows taken from the feature buffer instead of the token table */
    rt_feature_ref feature;  /* live, pinned for the step */
    uint32_t feature_row;    /* first row inside the feature slot */
    uint32_t reserved;       /* 0 */
} rt_embed_span;                                                                          /* 24 */

#define RT_INJECT_INPUT       0u  /* level `level` replaces the embedding rows of each span */
#define RT_INJECT_AFTER_LAYER 1u  /* level `level` is added to the residual stream after layer `layer` */
typedef struct rt_injection { uint32_t site; uint32_t layer; uint32_t level; uint32_t reserved; } rt_injection; /* 16 */
```

- `rt_model_desc` gains `injections` / `injection_count` and `feature_levels` (0 = text model: every v3 addition is inert). Discovery fills the table from the checkpoint (e.g. Qwen3-VL: input level 0, then the DeepStack levels added after the first decoder layers). Nothing in the engine names a vision family; it executes the table.
- `rt_pool_desc` gains `feature_count` and `feature_rows` (rows per slot); `rt_engine_caps` reports `feature_bytes`.
- `rt_seq_plan` gains `embed_offset` / `embed_count` into the new `rt_step_plan.embed_spans` array (88 → 96 and 72 → 88 bytes; static asserts updated).
- New calls: `rt_feature_alloc/free` and `rt_feature_read/write` (host copy, for persistence and for the text proof). Later a ViT executor writes slots on the device directly.
- Token ids at span positions stay in `tokens`: the executor ignores them for embedding, the scheduler uses them plus each span's content digest (SHA-256 of the rows, supplied by Rust) in the prefix-cache chain hash, so equal features hit and different features miss.
- Validator rules: spans inside the query, non-overlapping, rows inside the slot, refs live and distinct-or-read-only, `level < feature_levels`, `layer < layer_count`; receipts include feature generations like pages.

# 5. Text-only proof (gates to preregister before any live run)

- **T1 embedding equivalence:** the model's own embedding rows for a prompt, written to a feature slot and fed as one span, give bitwise-identical tokens, logits and states to feeding the token ids (same op shapes).
- **T2 inert injection:** an all-zero level injected after several layers is bitwise-identical to no injection.
- **T3 known injection:** a fixed nonzero level injected after layer *k* matches an mlx-lm forward with the same hook. Defect-sensitive criteria only (top-1 and greedy continuation), because F1 showed MoE routing near-ties make logit NRMSE unusable as a correctness gate on this model.
- **T4 cache identity:** the same span content hits the prefix cache; one changed row misses.
- **T5 resident pools:** host↔device bytes per step independent of context length (counter); outputs bitwise-identical to the host-copy executor (M1.1); decode tokens/s reported, no threshold.
- **T6 lazy assignment:** under forced page pressure, preemption by recompute changes no token (greedy and seeded) and conservation holds; the pool is never reserved for `max_new_tokens`.
- **T7 durability:** cached blocks and snapshots written to the SurrealDB tier and adopted after restart serve identical tokens (re-run of stores slice 1 on the real model).

# 6. Order of work

0. Profile one M1.1 decode step (no code change to the forward): host copy in/out, graph build, GPU time from Metal timestamps, sampling. This decides whether resident pools, graph persistence or kernels come first; nothing below is ordered by assumption.
1. Resident pools on the existing v2 ABI (T5 against M1.1). This removes the per-step copies.
2. Lazy assignment with recompute preemption in `SchedulerCore` (T6; reference-executor tests first, then the real model).
3. ABI v3: feature store, embed spans, injection table, Rust mirrors and discovery (T1–T4).
4. Durability on the real model (T7).
5. Preregistered ablation: `core_lm` Metal kernels (`quant_gemv`, exact K/V) vs the MLX forward.
6. Vision: a ViT executor that fills feature slots on the device; vision-bearing checkpoint.

# 7. Interactions and open questions

- Pending decisions from `RT_MOE_E2E_DESIGN.md`: A1 (calibrated logit bound) and M1b (boundary snapshot for the last prefill chunk). M1b also matters for T4/T7 on hybrid models.
- Preemption by recompute vs swap-out to SurrealDB: recompute first (simplest, deterministic); swap-out as a separate arm.
- Feature dtype and slot size (`feature_rows`): f32 for the proof; a ViT's real row counts decide the production size.
- Whether a ViT runs inside the engine as another typed executor stage (recommended: it writes feature slots on the device, no host round-trip) or outside.
