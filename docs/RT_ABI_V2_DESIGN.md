---
title: "rt ABI v2 — per-layer model geometry"
document_type: "architecture"
version: "1.0.0"
date: "2026-11-18T09:00:00Z"
implementation_date: "2026-11-18T00:00:00Z"
author: "Claude for Stewart Barteau"
reviewers: []
status: "implemented"
related_files:
  - {path: "native/rt/rt_abi.h", lines: null, role: "primary"}
  - {path: "src/rt/abi.rs", lines: null, role: "primary"}
  - {path: "src/rt/discover.rs", lines: null, role: "primary"}
related_issues: []
related_documents: ["RUNTIME_SPLIT_DESIGN.md", "RT_ENGINE_STRUCTURE.md", "RT_ROPE_TPPE_AB_PREREGISTRATION.md"]
tags: ["abi", "model-agnostic", "tppe", "rope"]
---

# Context

Owner constraint (2026-11-18): the runtime is model-agnostic. ABI v1 described one attention geometry and one RoPE for the whole model and only full/sliding/gated-delta layers, so Gemma 4 (per-layer head_dim, proportional partial RoPE, KV sharing, scale 1.0), Nemotron-H (Mamba2, MLP-only, NoPE attention) and Muse-Glimmer (NoPE global layers) could not be represented, and discovery guessed. Semantics below were read from the installed mlx-lm 0.32.3 model sources (`gemma4_text.py`, `nemotron_h.py`, `muse_glimmer.py`, `rope_utils.py`), not inferred.

# Decision

`RT_ABI_VERSION = 2`. All geometry moves into a 64-byte per-layer descriptor:

| Field | Meaning |
|---|---|
| `kind` | FULL_ATTENTION 1, GATED_DELTA 2 (was LINEAR_RECURRENT), SLIDING_ATTENTION 3, MAMBA2 4, MLP_ONLY 5 |
| `mlp_kind` | DENSE 1, MOE 2, NONE 3 (mixer-only blocks) |
| `window` | sliding window (> 0 iff SLIDING) |
| `position_scheme` | NONE 0 (NoPE), ROPE 1, TPPE 2 |
| `q_heads`, `kv_heads`, `head_dim` | per layer (attention kinds) |
| `rope_dims` | rotated dims (even) |
| `rope_split` | HALF_SPLIT pair offset: pair i = (i, i + rope_split); Qwen partial: rope_dims/2, proportional: head_dim/2 |
| `rope_freq_dims` | exponent denominator: angle = pos · theta^(−2i / rope_freq_dims); Qwen partial: rope_dims, proportional: head_dim |
| `rope_layout` | HALF_SPLIT 1 (mlx `traditional=False`), INTERLEAVED 2 (pairs 2i, 2i+1) |
| `kv_source` | −1 = own KV; else an earlier attention layer of identical KV geometry whose pages this layer reads (no pages of its own) |
| `rope_theta`, `attn_scale` | per layer; `attn_scale` > 0 (Gemma 4: 1.0; others 1/√head_dim) |
| `state_bytes` | recurrent state per sequence (GATED_DELTA, MAMBA2) |

`rt_model_desc` keeps only model-wide fields (hidden, vocab, dtype, total `recurrent_state_bytes` = Σ layer state, identity) plus a `const rt_tppe_desc*` (required iff a layer uses TPPE). `rt_engine_caps.kv_heads/head_dim` become `max_kv_heads/max_head_dim`.

KV pages lay out per KV-owning layer: `[slot][kv:K,V][page slot][kv_head][head_dim]` with each slot's size from its own geometry, prefix-summed. The Metal kernel takes the layer's base offset and geometry as parameters instead of a uniform layer index.

# Discovery

Per-feature parsing (no model-name allowlist), refusing anything still unrepresentable by name: `layer_types` / `hybrid_override_pattern` / `layers_block_type` / interval fallback; `global_head_dim`; `num_kv_shared_layers` (last N layers reuse the last earlier layer of the same type, as mlx-lm's `previous_kvs`); per-layer-type `rope_parameters` including `proportional`; `no_rope_layers` / NoPE; Mamba2 state = (conv_kernel − 1)·(H·P + 2·G·N) + H·P·N floats; gated-delta state as before. Still refused: encoders, RoPE scaling types other than default/mrope/proportional, K=V attention, per-layer inputs are recorded as executor concerns, not ABI geometry.

# Consequences

Every v1 consumer changes (engine validation, reference executor, attention oracle, Metal params, Rust mirror, discovery, tests). Nothing external depends on v1 yet. Real-model execution still needs an MLX executor; v2 only makes the geometry representable and tested.

# Changelog

1.0.0 — 2026-11-18 — Written before implementation.
1.1.0 — 2026-11-18 — Implemented and COMPONENT-TESTED: discovery of all 10 local checkpoints (8 decoders exact, 2 encoders refused); every family runs end to end on the reference engine at toy scale under RoPE and TPPE; Metal kernel takes per-layer slot geometry (11/11 GPU gates).

