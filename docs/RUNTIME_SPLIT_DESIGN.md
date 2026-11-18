---
title: "Rust/tokio scheduler and C++ execution engine split"
document_type: "architecture"
version: "1.0.1"
date: "2026-11-18T00:00:00Z"
implementation_date: null
author: "Claude for Stewart Barteau"
reviewers: []
status: "draft"
related_files:
  - path: "native/mlx_bridge.h"
    lines: "1-140"
    role: "primary"
  - path: "native/mlx_bridge.cpp"
    lines: null
    role: "primary"
  - path: "native/state_table.h"
    lines: null
    role: "supporting"
  - path: "build.rs"
    lines: "1-64"
    role: "config"
related_issues: []
related_documents: ["VLLM_METAL_BASELINE_PREREGISTRATION.md", "ASYNC_COMPLETION.md", "SERVING_ARCHITECTURE.md", "NATIVE_QWEN_GENERATION.md", "NEXT_STEPS.md"]
tags: ["architecture", "scheduler", "engine", "paged-kv", "determinism", "abi"]
---

# Executive Summary

Evidence label: **PROPOSED**. Nothing in this document is implemented or measured.

Rust with tokio owns every scheduling decision. A C++ engine owns every GPU byte and executes one fixed step plan at a time. The two sides talk through a small, handle-based C interface: Rust submits a plan and gets a ticket; a Metal completion handler wakes the tokio task; Rust collects a result with a receipt. The engine is model-agnostic: it builds the forward pass from the discovered architecture using stock MLX operations and owns only three custom pieces — paged variable-length attention, the page pool, and block-aligned recurrent-state snapshots. The hyperbolic page policy stays in Rust; the engine sees only page IDs.

# Context

- The owner decided on 2026-11-17: Rust/tokio scheduler, C++ runtime engine, for speed and determinism.
- The repository already crosses this boundary: `native/mlx_bridge.cpp` and `native/qwen_{model,batch,device,mtp}.inc` call MLX C++ through `rs_*` C functions, built by `build.rs`.
- Those functions are model-specific (`rs_qwen_*`). Adding a model currently means new C++.
- `SERVING_ARCHITECTURE.md` rejects `--kv-layout paged` until qualified; `NEXT_STEPS.md` item 4 asks for native paged attention with hybrid prefix-state boundaries.
- vllm-metal v0.28 shows that on Apple Silicon only the attention layer needs replacing: it packs all scheduled queries into one `[total_q, H, D]` tensor, a Metal kernel binary-searches `cu_seqlens` to find each token's request, and recurrent (GDN) state is saved at the same block boundaries as attention KV (experimental `align` mode).
- Strict held-out qualification is still 15/16 (`native-heldout.tsv`, strict `no` vs `No.`). Speed work does not change that gate.

# Decision

## Ownership

| Concern | Owner |
|---|---|
| Admission, queues, fairness, chunked-prefill sizing, cancellation, budgets | Rust |
| Page policy: which pages stay resident, are evicted, spilled or prefetched (LRU or hyperbolic) | Rust |
| Page identity: digest, provenance, SurrealDB tensor-page binding | Rust |
| Sampling seeds and speculative acceptance policy | Rust (decided in the plan) |
| Weights, page pool memory, graph build/compile, kernels, command buffers | C++ |
| Plan validation (bounds, page ownership, generations) | C++, independently of Rust |

## Interface (plain C, handle-based)

Proposed names; final signatures are settled in the implementation spec.

- `rt_engine_create(const rt_model_desc*, const rt_pool_desc*, rt_error*) -> rt_engine*` — loads weights from an immutable fingerprinted manifest; reads architecture from the checkpoint config.
- `rt_engine_describe(rt_engine*, rt_engine_caps*)` — layer count and kinds (full attention / linear recurrent / MoE), KV heads, head dim, position scheme, page size in tokens, dtypes, supported determinism modes. Rust schedules from this, never from hardcoded constants.
- `rt_submit(rt_engine*, const rt_step_plan*, uint64_t* ticket)` — non-blocking; copies the plan at submit, so Rust buffers are free immediately.
- Completion: Metal `addCompletedHandler` calls `rt_on_complete(void* ctx, uint64_t ticket)`; the Rust side resolves a tokio oneshot. Tokio never blocks on the GPU.
- `rt_collect(rt_engine*, uint64_t ticket, rt_step_result*)`.
- Pages: `rt_page_alloc / free / copy / spill / restore` using `rt_page_ref { uint32 index; uint32 generation; }`. A stale generation is rejected, never silently read.
- Recurrent snapshots: `rt_snapshot_save / restore` at block boundaries, same generation tagging.

## Step plan (immutable after submit)

`plan_id`, determinism mode, packed tokens, `cu_seqlens`, and per sequence: `seq_id`, query length, context length, first position, block-table slice, recurrent snapshot in/out refs, sampling spec (greedy, or seeded with explicit seed and parameters), and optional draft tokens. The result returns per sequence: sampled tokens, accepted-draft count, new snapshot ref, encode and GPU timings, and a receipt digest over (plan bytes, engine identity, input page generations, output tokens).

## Threading

One dedicated, pinned OS thread encodes all command buffers. In-flight work stays capped at the existing 2-slot default / 3 optional (`ASYNC_COMPLETION.md`).

## Determinism is a mode

- `deterministic`: fixed tile and split sizes, no floating-point atomics, a per-query attention reduction order independent of batch composition, bucketed shapes so MLX does not recompile mid-run.
- `fast`: unconstrained. Its cost relative to `deterministic` is measured, not assumed.

## Model-agnostic engine

Stock layers run as ordinary MLX operations assembled from the discovered config. Only paged varlen attention, the page pool and aligned snapshots are custom. The existing `qwen_*.inc` path is kept unchanged as the reference oracle, not deleted.

# Consequences

Good: no wrapper between engine and MLX/Metal; a new model needs config discovery, not new C++; page policy can be A/B tested without rebuilding the engine; every step is replayable from its plan.

Bad: two languages to keep memory-safe across a boundary. C++ page-ownership bugs corrupt output silently. Mitigations: generation-tagged refs, C++-side plan validation, AddressSanitizer/UndefinedBehaviorSanitizer builds in CI, fuzzing of the plan validator.

# Alternatives Considered

| Alternative | For | Against |
|---|---|---|
| All-Rust engine via bindings | One language | Extra layer to MLX C++; owner chose C++ |
| vllm-metal as the whole server | Paged attention already works | Python scheduler; conflicts with the Rust-scheduler decision. Kept as baseline B0 |
| C++ for scheduler too | One native runtime | Loses tokio's async control model |
| Keep per-model `rs_qwen_*` ABI | Already works | Every model needs new C++ |

# Gates Before Any Claim (in order)

1. B0 baseline frozen and measured — `VLLM_METAL_BASELINE_PREREGISTRATION.md`.
2. Held-out qualification: 16/16 on the unchanged `fixtures/native-heldout.tsv`, against independent reference logits. Expectations are never edited to pass.
3. Engine N1 dense equivalence against the FP32 reference under the existing continuation bound; cached-prefix vs full-prefill equivalence; recurrent snapshot restore equivalence.
4. Determinism gate: identical logit hashes across batch sizes {1, 2, 4, 8, 16} and prefill chunk sizes in `deterministic` mode.
5. N1 vs B0 on the frozen B0 protocol.
6. Only then: a separately preregistered one-variable A/B, H0 (LRU / chain-hash eviction) vs H1 (Poincaré placement), measuring hit rate, TTFT and memory. Reuse remains exact-prefix only: RoPE positions and causal state bind KV to its prefix, so H1 changes placement and eviction, not what is reusable.

# Literature Grounding

Archived (exact bytes) and BM25-indexed in the embedded Qdrant Edge shard on 2026-11-17, read back and hash-checked; receipt: `evidence/research-ingest/runtime-split-sources-20261117-230011.json`. SGLang was already archived (sha256 `161e0a01…`) and retrieves at BM25 rank 1 under its indexed title `kv-batching-mechanics__2023-SGLang`.

- Kwon et al., "Efficient Memory Management for Large Language Model Serving with PagedAttention", 2023, arXiv:2309.06180.
- Zheng et al., "SGLang: Efficient Execution of Structured Language Model Programs" (RadixAttention), 2023, arXiv:2312.07104.
- vLLM project, "Announcing vllm-metal: Concurrent Serving on Apple Silicon", 2026-09-22, https://vllm.ai/blog/2026-09-22-vllm-metal-v0-28-0.
- He and Thinking Machines Lab, "Defeating Nondeterminism in LLM Inference", 2025 (batch-invariant kernels).

# Testing Evidence

None. This is a design record. Required tests are listed under Gates.

# Deployment / Rollout

Behind a new engine flag; the existing `rs_qwen_*` path remains default until gates 2–5 pass.

# Next Stage of Implementation

Run B0. In parallel, write the implementation spec for `rt_*` (exact structs, error codes, validator rules) and the determinism test harness.

# What We Learned

The vllm-metal design confirms that the custom surface of an Apple Silicon engine can be one attention layer plus memory management; everything else is stock.

# Changelog

1.0.0 — 2026-11-18 — Design recorded before implementation, per owner decision of 2026-11-17.
1.0.1 — 2026-11-18 — Literature archived in Qdrant Edge; receipt linked.
