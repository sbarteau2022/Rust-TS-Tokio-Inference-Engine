# Rust-TS-Tokio-Inference-Engine

Model-agnostic v2/v3 inference runtime split across a Rust/Tokio control plane (`src/rt/`) and a C++20/ObjC++/Metal execution engine (`native/rt/`) communicating over **C ABI v3** (`native/rt/rt_abi.h`).

## Systems Architecture

```text
Tokenizer / Boundary I/O (examples/, future HTTP front in src/main.rs)
  │
  ▼
Rust Control Plane (src/rt/)
  ├── discover.rs          ──► config.json / safetensors index -> rt_model_desc + rt_weights_desc (RT_TENSORS_SAFETENSORS_V1)
  ├── scheduler.rs         ──► FCFS admission, decode-first chunked prefill, lazy page assignment, weighted StepBudget, boundary snapshots
  ├── pages.rs / policy.rs ──► Exact-prefix BlockManager (SHA-256 chain hashes) & leaf-first PagePolicy (LRU default, WAKMan, experimental hyperbolic)
  ├── ctx_trie.rs          ──► L0/L1 typed context trie & Q32.31 (H^3 x T^2 LorentzVector) addressing (src/cordic.rs)
  ├── active_inference.rs  ──► Fail-closed Q32.31 lexicographic resource selector, anti-reward-hacking bounds, & ConclusionDag
  ├── georesolver.rs       ──► Geometric coordinate/address resolution helpers
  └── store/               ──► Persistent KV tier (SurrealDB + FlatBuffers schema/kv_blob.fbs + SQLite receipts)
  │
  ▼  C ABI v3 (rt_abi.h / src/rt/abi.rs — typed structs only, zero JSON in C++)
C++ / Metal Execution Engine (native/rt/)
  ├── rt_engine.cpp             ──► Ticketed async worker, plan validation, SHA-256 step receipts
  ├── rt_page_pool.cpp          ──► Generation-tagged GPU-resident KV PagePool
  ├── rt_snapshot_store.cpp     ──► Generation-tagged GPU-resident recurrent SnapshotStore
  ├── rt_embed_pool.cpp         ──► GPU-resident EmbedPool for ABI v3 rt_embed_span splices
  ├── rt_mlx_model_executor.cpp ──► Real-weight MLX 0.32.5 executor (native bfloat16, mx::compile, GPU argmax, draft_count > 0 + GdnReplay rollback)
  ├── rt_metal4_tensorops.mm    ──► Metal 4.1 MTLTensor (int4 + FP8 E8M0) & NAX kernels (matmul2d, MoE SwiGLU-in-registers, Split-KV, chunkwise GDN; exposed via rust_server::rt::metal4)
  └── rt_reference_executor.cpp ──► Deterministic CPU reference oracle for unit/contract tests
```

## Model-Agnostic Execution Policy

* **Layer-primitive dispatch:** Every layer dispatches solely on `rt_layer_desc::kind` (`RT_LAYER_FULL_ATTENTION`, `RT_LAYER_GATED_DELTA`, `RT_LAYER_SLIDING_ATTENTION`, `RT_LAYER_MAMBA2`) and `rt_layer_desc::mlp_kind` (`RT_MLP_MOE`, `RT_MLP_DENSE`, `RT_MLP_NONE`) over `RT_TENSORS_SAFETENSORS_V1`.
* **Native `bfloat16` (`RT_MODE_FAST`):** Quantized `scales`/`biases`, norm weights, `conv1d.weight`, embeddings, and all mixer/MoE activations run natively in `bfloat16` (with `A_log`, `dt_bias`, and gated-delta decay math kept in `float32`).
* **Exact attention parity & gated ablations:** Default attention (`mx::fast::scaled_dot_product_attention`) attends to all eligible causal/windowed keys in `PagePool`; Metal 4.1 `int4 + FP8 E8M0` and approximate paths remain explicitly gated until end-to-end qualification (`docs/RT_FORWARD_PASS_POLICY.md`).
* **Compiled fusion & zero-logit decode:** Hot elementwise/activation chains (`silu`, `swiglu`, `sig_mul`, and gated-delta decay/beta) are compiled via `mx::compile(..., shapeless=true)`. Greedy decoding runs `mx::argmax` on-GPU (`4` bytes/step host output).
* **Speculative verification (`GdnReplay`):** `MlxModelExecutor` supports `draft_count > 0` parallel verification (`L = query_len + D_draft`), partial KV slice writeback, and exact `GdnReplay` state rollback across `RT_LAYER_GATED_DELTA` layers.
* **Hyperbolic & persistent boundary:** `Q32.31` fixed-point CORDIC (`H^3 x T^2`) and fail-closed active-inference selection live in Rust (`src/cordic.rs`, `src/rt/active_inference.rs`) for addressing, trie matching, eviction, and `DiskSurrealSink` persistence.

## Building & Testing

### Prerequisites
* Rust toolchain (`cargo`)
* Native MLX **0.32.5** SDK under `vendor/mlx` (or `MLX_ROOT`) when building with `--features rt-mlx`
* macOS 27+ with Metal 4.1 `MTLTensor` support for `rt_m4_bench`

### Unit & Native Test Suites

```zsh
# Rust rt:: unit + scheduler + stores tests
cargo test --features "rt-engine rt-mlx rt-stores" --lib rt::

# Native C++ ASan + UBSan suite (8 binaries)
native/rt/tests/run_tests.sh

# Native MLX executor test (ASan + UBSan)
native/rt/tests/run_mlx_tests.sh

# Persistent KV store gate (ephemeral SurrealDB)
scripts/rt_stores_gate.sh
```

### Benchmarks & Reference Checkpoint Runs

```zsh
# Metal 4.1 TensorOps CPU-f32 parity + microbenchmarks (M5+ / macOS 27+)
cargo run --release --features "rt-engine rt-mlx" --example rt_m4_bench

# Single-prompt E2E generation
cargo run --release --example rt_generate --features "rt-engine rt-mlx" -- \
  ~/models/Qwen3.6Cyber --max-new 32 "Explain why paged KV caching matters."

# Step-level GPU/host profile
RT_MLX_PROFILE=1 cargo run --release --example rt_v3_gates --features "rt-engine rt-mlx" -- \
  profile ~/models/Qwen3.6Cyber

# MoE E2E reference gates
cargo run --release --example rt_moe_gates --features "rt-engine rt-mlx"
```

## Design Documents

* [RT_FORWARD_PASS_POLICY.md](docs/RT_FORWARD_PASS_POLICY.md) — Model-agnostic mixers, MoE, `bfloat16` policy, and `Q32.31` FEP boundary
* [RUNTIME_SPLIT_DESIGN.md](docs/RUNTIME_SPLIT_DESIGN.md) — Rust scheduler / C++ engine boundary
* [RT_UNIFIED_RUNTIME_DESIGN.md](docs/RT_UNIFIED_RUNTIME_DESIGN.md) — Unified runtime and operator-graph roadmap
* [RT_ABI_V3_DESIGN.md](docs/RT_ABI_V3_DESIGN.md) & [RT_ABI_V3_PREREGISTRATION.md](docs/RT_ABI_V3_PREREGISTRATION.md) — ABI v3 (`rt_embed_span`, `rt_injection`, resident pools, lazy page assignment)
* [RT_MOE_E2E_DESIGN.md](docs/RT_MOE_E2E_DESIGN.md) — Model-agnostic Hybrid Gated Delta Net + MoE executor design & reference checkpoint ledger
* [RT_SCHEDULER_DESIGN.md](docs/RT_SCHEDULER_DESIGN.md) — Synchronous scheduler core and Tokio driver
* [RT_STORES_INTEGRATION_DESIGN.md](docs/RT_STORES_INTEGRATION_DESIGN.md) — SurrealDB, FlatBuffers, and SQLite persistence
* [RT_CONTEXT_TRIE_DESIGN.md](docs/RT_CONTEXT_TRIE_DESIGN.md), [RT_CONTEXT_TRIE_PLACEMENT_PREREGISTRATION.md](docs/RT_CONTEXT_TRIE_PLACEMENT_PREREGISTRATION.md), & [RT_CONTEXT_TRIE_AUDIT.md](docs/RT_CONTEXT_TRIE_AUDIT.md) — Recurrent context typed trie and placement audit
* [RT_Q3231_BOUNDARY_RECONSIDER.md](docs/RT_Q3231_BOUNDARY_RECONSIDER.md) — `Q32.31` fixed-point boundary analysis
* [NEXT_STEPS.md](docs/NEXT_STEPS.md) — Current v2/v3 milestone log
