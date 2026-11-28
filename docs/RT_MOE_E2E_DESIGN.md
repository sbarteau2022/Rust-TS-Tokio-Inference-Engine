---
title: "rt v2/v3 Hybrid Gated Delta Net + MoE: model-agnostic real-weight MLX executor"
document_type: "design + preregistration"
version: "1.1.0"
date: "2026-11-28"
author: "Claude for Stewart Barteau"
status: "PROPOSED. Section 4 (preregistration) is frozen before any live run; amendments append with new arm IDs."
related_documents: ["RT_UNIFIED_RUNTIME_DESIGN.md", "RT_ABI_V2_DESIGN.md", "RT_ABI_V3_DESIGN.md", "RT_ENGINE_STRUCTURE.md"]
---

# 0. Owner decision

2026-11-27: "we need to choose one to implement e2e so we can get the server working. choose the Moe." The rt v2/v3 path (Rust `SchedulerCore` → C ABI → C++ engine) has never run real weights; every executor so far was a hash oracle. This slice brings up a **model-agnostic Hybrid Gated Delta Net + Full Attention + MoE** executor on real weights, using one MoE checkpoint as the initial reference target.

# 1. Reference checkpoint and why

| Candidate on disk | Mixers needed besides MoE | Reusable reference |
|---|---|---|
| **Qwen3.6Cyber** (reference checkpoint: 40 layers, 256 experts top-8, 4-bit affine) | gated delta (30 layers) + full attention (10) | `mlx-lm` reference R1 |
| Nemotron-3-Nano-Omni (`nemotron_h`) | Mamba2 + attention | upcoming (`RT_LAYER_MAMBA2`) |
| Inkling2-mini (`inkling2_loop`) | looped core, relative position, MTP | upcoming |

Initial reference checkpoint: **Qwen3.6Cyber**. It is the first MoE checkpoint on disk with an independent reference implementation (`mlx-lm` 0.32.2 / `mlx-vlm` 0.8.1). No pure-attention MoE checkpoint is on disk, so `RT_LAYER_GATED_DELTA` and `RT_LAYER_FULL_ATTENTION` are implemented together under `RT_MLP_MOE`.

Vision: the reference checkpoint is a text-only export (`vision_config` null, 0 vision tensors). Vision towers over this text backbone are additive to this slice (tower port + `rt_embed_span` splice in ABI v3) and out of scope here.

Reference checkpoint facts (read 2026-11-27): hidden 2048; 16 query / 2 KV heads, head_dim 256, `attn_output_gate` true, q/k RMSNorm; partial RoPE 0.25 → 64 rotated dims, half-split, theta 1e7, `mrope_section` [11,11,10] (text-only: all three position ids equal, which reduces to plain RoPE); gated delta 16 key / 32 value heads of dim 128, conv kernel 4; MoE 256 experts, top 8, expert and shared intermediate 512, shared expert with sigmoid gate; vocab 248,320; untied lm_head; default quant 4-bit group 64, `mlp.gate` and `shared_expert_gate` 8-bit group 64 (80 overrides); norm weights already shifted (means 0.88–2.63); 1 MTP layer (ignored). Machine: Mac17,8, 48 GiB.

# 2. Design

## 2.1 ABI: one additive typed descriptor (ABI stays v2)

`rt_layer_desc` / `rt_model_desc` already carry layer kinds, attention geometry, RoPE, `state_bytes`, `weights_manifest` and `weights_sha256`. Real weights also need MoE geometry, gated-delta geometry, attention flags, norm epsilon, quantization and the shard list. Per the one-protocol rule these travel as a typed struct, never JSON:

- `rt_quant_rule { const char* module; uint32_t group_size; uint32_t bits; }` — per-module override.
- `rt_weights_desc` — `tensor_naming` (`RT_TENSORS_SAFETENSORS_V1`, model-agnostic safetensors naming schema), shard paths, tensor prefix, default group/bits, quant rules, `norm_eps`, `attn_output_gate`, `attn_qk_norm`, `moe_experts`, `moe_top_k`, `moe_intermediate`, `moe_shared_intermediate`, `moe_norm_topk_prob`, `gd_key_heads`, `gd_value_heads`, `gd_key_dim`, `gd_value_dim`, `gd_conv_kernel`, `tie_embeddings`; static-asserted size.
- New entry point `rt_engine_create_weighted(model, weights, pool, cb, ctx, err)`. `rt_engine_create` is unchanged for unweighted test executors. Weighted creation requires `pool.executor == RT_EXECUTOR_MLX`, a non-NULL `weights_manifest`, and a build with `rt-mlx`, else `RT_UNSUPPORTED`.

Rust discovery (`src/rt/discover.rs`) fills `rt_weights_desc` from `config.json` and `model.safetensors.index.json` (shards, quant rules, naming schema detected from tensor names). C++ never parses JSON and never branches on model family names.

## 2.2 Loader (C++, `rt_mlx_model_executor.cpp`)

- `mx::load_safetensors` per shard on CPU, keep tensors under the configured `prefix`, drop `mtp.*`.
- Layout sanitization: if any `conv1d.weight` has last dim != 1 (raw HF layout), swap axes 1 and 2 and add 1.0 to the shifted norm weights (`.input_layernorm.weight`, `.post_attention_layernorm.weight`, `model.norm.weight`, `.q_norm.weight`, `.k_norm.weight`). MLX-converted checkpoints need neither.
- Cast floating tensors (bf16/f16) to float32 in this baseline slice (`RT_MODE_DETERMINISTIC`); fast 16-bit execution (`RT_MODE_FAST`) is layered on top per `RT_ABI_V3_DESIGN.md`.
- Fail closed: every tensor the forward uses is checked for presence, dtype, and shape against `rt_model_desc` / `rt_weights_desc` before the engine is returned (`RT_INVALID_ARGUMENT` naming the tensor).

## 2.3 Forward (C++, `rt_mlx_model_executor.cpp`, MLX ops)

Per plan, sequences run **one at a time** in plan order (batch invariance by construction; cross-sequence batching is a later, separately gated change). For one sequence with query tokens at positions `[context_len, context_len + q)`:

1. Embedding: gather + `dequantize` to float32 (plus any ABI v3 `rt_embed_span` splices from `EmbedPool`).
2. Per layer (dispatched strictly on `rt_layer_desc::kind` and `rt_layer_desc::mlp_kind`): `input_layernorm` (RMSNorm) → mixer → residual add → `post_attention_layernorm` → MLP → residual add.
   - **Full attention (`RT_LAYER_FULL_ATTENTION`):** `q_proj` (with optional `attn_output_gate` split); optional `q_norm`/`k_norm` RMSNorm; partial half-split RoPE at the absolute positions; past K/V gathered from the GPU-resident `PagePool` (`kv_layout`), concatenated with new K/V; `mx::fast::scaled_dot_product_attention` with `window_size = -1` and lower-right causal mask; optional `o_proj(y · sigmoid(gate))`. New K/V written into `PagePool`.
   - **Gated delta (`RT_LAYER_GATED_DELTA`):** conv state and recurrent state read from `SnapshotStore` (`snapshot_in`, zeros when `context_len == 0`); `in_proj_qkv/z/a/b`; depthwise `conv1d` + SiLU; q/k L2-normalisation with `1/Dk` and `1/√Dk` scales; `g = exp(-exp(A_log) · softplus(a + dt_bias))`, `beta = sigmoid(b)`; `mx::fast::gated_delta_update`; gated RMSNorm with `SiLU(z)`; `out_proj`. Both states written to `snapshot_out`.
   - **MoE (`RT_MLP_MOE`):** router `gate` → softmax → top-k (`argpartition`) → renormalise when `norm_topk_prob`; `gather_qmm` over `switch_mlp` (`up_proj`, `gate_proj`, `down_proj`, sorted when `L * k >= 64`); `SiLU(gate) · up`; weighted sum; optional `shared_expert` `down(SiLU(gate) · up) × sigmoid(shared_expert_gate)`; add.
3. Final norm, `lm_head` (or tied `embed_tokens`) on the last row, float32 logits; sampling via `rt_sampling.h` (greedy lowest-index tie-break; seeded softmax/top-k/top-p).

Snapshot layout (opaque to the host): per gated-delta layer in layer order, `[state Hv·Dv·Dk | conv (K−1)·(2·Hk·Dk + Hv·Dv)]`, matching `discover.rs::gated_delta_bytes`.

Unsupported in this slice (constructor or per-sequence `RT_UNSUPPORTED`): dense MLP, Mamba2, sliding attention, KV-sharing, TPPE, drafts, vision.

## 2.4 Server entry

`examples/rt_generate.rs`: tokenizer (`tokenizers`, at the model boundary only) → `discover` + weights descriptor → `Engine::create_weighted` → scheduler driver `spawn` → `generate` → detokenize. Prompts in, text out, through the real scheduler (paging, prefix cache, snapshots). HTTP wiring follows once these gates pass.

# 3. Costs this slice accepts (stated, not hidden)

- Past K/V is copied from host f32 pages into MLX arrays every step, and new K/V copied back (about 40 KiB per context token across the 10 attention layers). Recurrent state is copied in and out per step (about 63 MiB per sequence). This is O(context) host traffic per step. Lazy 16-bit device-resident K/V (RC5) and paged attention remove it later.
- Sequences in one plan run serially.
- Float32 activations; scales/biases held as float32.

No speed claim follows from this slice.

# 4. Preregistration (frozen 2026-11-27, before any live run)

**Arm M1:** rt v2 engine, `RT_EXECUTOR_MLX` with `rt_weights_desc`, checkpoint `~/models/Qwen3.6Cyber` (identity: `discover` manifest fingerprint recorded in evidence), page_tokens 16, deterministic mode.

**Reference R1:** mlx-lm 0.32.2 on MLX 0.32.4 (`~/mlx-dspark-inkling-0213-venv`), `mlx_lm.load` of the same directory, all floating parameters cast to float32, its own KV cache. Offline judge only; never in the serving path. Fallback **R2** (only if R1 cannot load the checkpoint, recorded): mlx-vlm 0.8.1 `qwen3_5_moe` language model, same casting.

**Prompts** (UTF-8, tokenized with the checkpoint `tokenizer.json`, no special tokens added; the token ids and their SHA-256 are written to evidence on first tokenization and are then fixed):

| id | text |
|---|---|
| P1 | `The capital of France is` |
| P2 | `def fibonacci(n):\n    """Return the n-th Fibonacci number."""\n` |
| P3 | `Explain in one sentence why the sky is blue.` |
| P4 | `Rust's ownership model gives every value a single owner. When the owner goes out of scope the value is dropped, and borrowing lets other code read or mutate it for a bounded lifetime without taking ownership. The borrow checker enforces these rules at compile time, which removes whole classes of memory errors such as use-after-free and data races, at the cost of a steeper learning curve for programmers coming from garbage-collected languages.` |
| P5 | P4 + `\n\n` + P2 + `\n\n` + P4 + `\n\n` + P3 |
| P6 | `1, 2, 3, 4, 5,` |
| P7 | `Bonjour, je m'appelle Claude. 日本語も少し話せます。` |
| P8 | `<|im_start|>user\nWrite a haiku about autumn.<|im_end|>\n<|im_start|>assistant\n` (special tokens parsed) |

**Gates** (all must pass for COMPONENT-TESTED):

- **G1a prefill parity:** for every prompt, M1 last-position logits vs R1: NRMSE = ‖Δ‖₂/‖ref‖₂ ≤ 2e-3 and identical top-1. The threshold is set a priori, not calibrated; a failure is root-caused (router near-tie expert flip vs defect) before any amendment.
- **G1b greedy continuation:** 32 greedy tokens through the full Rust scheduler driver equal R1's 32 greedy tokens for every prompt. A divergence counts as a pass only if R1's top-2 logit margin at that step is < 1e-2 (recorded), and for at most 1 of 8 prompts.
- **G2 continuity (P5):** one-shot prefill vs (b) 7-token chunked prefill and (c) prefill of n−8 tokens then 8 single-token steps: final logits NRMSE ≤ 1e-3 and identical top-1.
- **G3 determinism:** the same plans (P1, P5 + 16 greedy steps) on two fresh engines give bitwise-identical tokens, logits and receipts. Falsifier: any difference → the engine advertises `RT_MODE_FAST` only.
- **G4 concurrency:** three concurrent greedy requests (P1, P3, P6; 24 tokens) through the driver are token-identical to each run alone.
- **G5 prefix reuse:** P5, then P5 + `\n\nSummarize the above.` on the same driver: the second request hits ≥ 1 cached prefix page and its tokens equal a cold run on a fresh driver.
- **G6 fail-closed:** missing shard, missing tensor, wrong expert count, a dense-MLP model and a build without `rt-mlx` each return their stated status with the offending name.
- **G7 suites:** `native/rt/tests/run_tests.sh`, `native/rt/tests/run_mlx_tests.sh`, `cargo test rt::` with `rt-engine` and with `rt-engine rt-mlx`: zero failures. A red suite stops everything downstream.

**Report only (no thresholds, LIVE-MEASURED):** load seconds, peak memory, prefill and decode tokens/s.

**Evidence:** `evidence/rt-moe-e2e/` (prompt ids + SHA-256, R1 versions, logits summaries, receipts, judge JSON). Failed and partial runs are kept in the ledger below.

# 5. Failure ledger

**Run 1, 2026-11-27, arm M1** (`rt_moe_gates run`, evidence `evidence/rt-moe-e2e/judge.json`; freeze check `ok` before the run; suites G7 green before the run: native ASan 8/8, native MLX 1/1, `cargo test rt::` 126/126 with `rt-engine` and with `rt-engine rt-mlx`). R1 = mlx-lm 0.32.2 / MLX 0.32.4, float32. Prompt ids SHA-256 `77471bd9…12c9`.

| Gate | Result | Numbers |
|---|---|---|
| G1a | **FAIL** | top-1 identical 8/8; NRMSE P1 5.2e-5, P8 7.8e-4 (pass); P2 8.0e-3, P3 3.1e-2, P4 4.6e-3, P5 3.5e-2, P6 4.8e-3, P7 5.0e-2 (fail) |
| G1b | PASS | 32 greedy tokens identical to R1 on 8/8 prompts (0 near-ties used) |
| G2 | **FAIL** | P5 7-token chunked vs one-shot NRMSE 3.2e-2; n−8 + 8 singles 8.8e-4; top-1 identical in all three |
| G3 | PASS | two fresh engines: tokens, final logits (bitwise) and all 17 receipts identical |
| G4 | PASS | P1/P3/P6 concurrent = alone, token for token |
| G5 | **FAIL** | warm prefix hit 0 tokens (tokens warm = cold) |
| G6 | PASS | dense MLP → UNSUPPORTED; missing shard / missing tensor / wrong expert count → INVALID_ARGUMENT naming the file or tensor; no-`rt-mlx` build → UNSUPPORTED (cargo test) |

Verdict for M1: **not COMPONENT-TESTED** (G1a, G2, G5 fail). Report-only (LIVE-MEASURED, single runs): load 3.0–3.1 s warm (5.6 s first), peak footprint 26.3 GB, one-shot prefill 191–1100 tok/s (5–200 tokens), two-sequence decode 34.5 tok/s aggregate, single-request driver decode ≈ 4 tok/s in the first smoke.

**F1 — G1a and G2, root cause (diagnostics, not gates):** `judges/rt_moe_rootcause.py`, `rt_moe_rootcause_kernel.py`, `rt_moe_rootcause_flips.py`; evidence `rootcause.json`, `rootcause_kernel.json`, `rootcause_flips.json`, M1 logits in `m1_run1/` (M1.1 logits in `m1/`).
- R1 against itself, one-shot vs 7-token chunked prefill: NRMSE up to 3.6e-2 (P5, 1157 of 8000 top-8 expert sets differ); smallest k-th vs (k+1)-th router probability gap 3.9e-8.
- R1 with only its gated-delta kernel swapped for `mx.fast.gated_delta_update` (the op M1 uses), "R1k": R1k vs R1 NRMSE up to 3.6e-2, with top-8 expert-set flips on 7/8 prompts (none on P1, the prompt where M1 vs R1 is 5.2e-5).
- M1 vs R1k: P1 5.2e-5, P2 4.3e-4, P3 1.4e-4, P6 3.3e-4; P4 5.2e-3, P5 5.5e-3, P8 3.0e-3; P7 4.4e-2.
- Conclusion: the a-priori 2e-3 threshold is below this MoE checkpoint's reference-to-itself variability. Float32 differences between equally valid kernels cross top-8 routing near-ties and cascade into percent-level last-position logits while top-1 and greedy continuations stay identical. No formula defect found so far; P7's residual against R1k is not yet explained beyond the same mechanism. An independent fresh-context code review was requested; its result is appended below when it lands.
- G2 is the same mechanism inside M1 (R1's own chunked-vs-one-shot drift on P5 is 3.6e-2, larger than M1's 3.2e-2).
- **Independent review (fresh-context agent, owner-approved, read-only), 2026-11-27:** no formula defect found; attention, gated delta, MoE sort/unsort, loading, quant keys and the Rust FFI checked line by line against mlx-lm. Findings fixed: (1) gated-delta q scale squared in float was 1 ulp below mlx-lm's double-computed `inv_scale**2` (now computed in double, rounded once); (4) `norm_topk_prob` default is False for `qwen3_next` in mlx-lm (discovery now matches; this checkpoint unaffected; unit test added). Open, not fixed: mlx-lm fuses SiLU / swiglu / compute_g with `mx.compile`; M1 runs separate ops; `lm_head` on one row vs all rows (both numeric-path only).
- **Post-review diagnostic (arm M1.1 = M1 + fixes 1 and 4; frozen gates NOT re-run; M1's run-1 verdicts stand):** suites green again (native 8/8, MLX 1/1, cargo 126/126 both feature sets). M1.1 vs R1k (`rootcause_kernel.json`; run-1 values kept in `rootcause_kernel_run1.json`, `m1_run1/`): P1 5.2e-5, P2 3.9e-3, P3 1.2e-4, P4 3.2e-3, P5 3.2e-2, P6 4.2e-4, **P7 2.7e-4 (was 4.4e-2)**, P8 5.3e-4. Top-1 identical everywhere. A 1-ulp change in one scalar moved per-prompt NRMSE by up to 160× in both directions, which removes P7 as evidence of a defect and confirms that per-prompt logit NRMSE on this model measures routing near-ties, not correctness.

**Correction (2026-11-27):** the "≈ 4 tok/s per request" quoted earlier came from the first cold smoke (16 tokens, including first-use kernel compilation) and was wrongly attributed to per-step host copies. Warm figures from run 1: G1b 256 generated + 361 prefilled tokens in 7.64 s through the driver (≥ 33 tok/s), G3 34.5 tok/s aggregate decode over two sequences. Nothing is profiled; no cause is claimed.

**F2 — G5, root cause:** `SchedulerCore::next_step` (scheduler.rs ≈ line 816) aligns a prefill chunk end to a page boundary only when that chunk does not finish the prompt (`q < pending`). With `prefill_chunk` 512 every gate prompt (≤ 214 tokens) is one chunk, so no recurrent snapshot is ever taken at a page boundary and hybrid prefix reuse never fires. Executor not involved; this is a scheduler limitation for hybrid (recurrent) models.

# 6. Proposed amendments (PROPOSED, awaiting owner decision; not applied)

- **A1 (new arm M1-A1, G1a′/G2′):** keep G1b, top-1 and G3 as the defect-sensitive gates and replace the fixed NRMSE bound with one calibrated to the reference's own path variability, measured per prompt: NRMSE(M1, R1) ≤ 2 × max(NRMSE(R1 chunk-7, R1), NRMSE(R1k, R1)), plus teacher-forced top-1 agreement at every prompt position ≥ 99 %. Because the bound would be chosen after seeing run 1, A1 is judged only on a **new frozen prompt set P9–P16**, never on P1–P8.
- **M1b (G5):** scheduler change: in hybrid align mode, when the final prefill chunk crosses at least one page boundary past `computed`, end it at the last boundary and finish the < page_tokens tail next step (≤ 1 extra step per prompt), so a boundary snapshot is cached. Needs a scheduler design note, a unit test, the existing scheduler gates re-run, then G5 re-run as arm M1b. (No-code alternative: `prefill_chunk = page_tokens`, much slower prefill.)
