# Rust-TS-Tokio-Inference-Engine

Model-agnostic v2/v3 inference runtime split across a Rust/Tokio scheduler (`src/rt/`) and a C++20/MLX execution engine (`native/rt/`) communicating over **C ABI v3** (`native/rt/rt_abi.h`).

## Systems Architecture

```
Tokenizer / Boundary I/O (examples/, future HTTP front in src/main.rs)
  │
  ▼
Rust Control Plane (src/rt/)
  ├── discover.rs       ──► config.json / safetensors index -> rt_model_desc + rt_weights_desc (RT_TENSORS_SAFETENSORS_V1)
  ├── scheduler.rs      ──► FCFS admission, decode-first chunked prefill, lazy page assignment, hybrid boundary snapshots
  ├── ctx_trie.rs       ──► Prefix trie & Q32.31 (H^3 x T^2 LorentzVector) addressing/eviction (src/cordic.rs)
  └── store/            ──► Persistent KV tier (SurrealDB + FlatBuffers schema/kv_blob.fbs + SQLite receipts)
  │
  ▼  C ABI v3 (rt_abi.h / src/rt/abi.rs — typed structs only, zero JSON in C++)
C++ Execution Engine (native/rt/)
  ├── rt_engine.cpp             ──► Ticketed async worker, plan validation, SHA-256 step receipts
  ├── rt_page_pool.cpp          ──► Generation-tagged GPU-resident KV PagePool
  ├── rt_snapshot_store.cpp     ──► Generation-tagged GPU-resident recurrent SnapshotStore
  ├── rt_embed_pool.cpp         ──► GPU-resident EmbedPool for ABI v3 rt_embed_span splices
  ├── rt_mlx_model_executor.cpp ──► Real-weight MLX 0.32.5 executor (native bfloat16, mx::compile, GPU argmax)
  └── rt_reference_executor.cpp ──► Deterministic CPU reference oracle for unit/contract tests
```

### Model-Agnostic Execution Policy

* **Layer-primitive dispatch:** Every layer dispatches solely on `rt_layer_desc::kind` (`RT_LAYER_FULL_ATTENTION`, `RT_LAYER_GATED_DELTA`, `RT_LAYER_SLIDING_ATTENTION`, `RT_LAYER_MAMBA2`) and `rt_layer_desc::mlp_kind` (`RT_MLP_MOE`, `RT_MLP_DENSE`, `RT_MLP_NONE`) over `RT_TENSORS_SAFETENSORS_V1`.
* **Native `bfloat16` (`RT_MODE_FAST`):** Quantized `scales`/`biases`, norm weights, `conv1d.weight`, embeddings, and all mixer/MoE activations run natively in `bfloat16` (with `A_log`, `dt_bias`, and gated-delta decay math kept in `float32`).
* **Compiled fusion & zero-logit decode:** Hot elementwise/activation chains (`silu`, `swiglu`, `sig_mul`, and gated-delta decay/beta) are compiled via `mx::compile(..., shapeless=true)`. Greedy decoding runs `mx::argmax` on-GPU (`4` bytes/step host output).
* **Hyperbolic & persistent boundary:** `Q32.31` fixed-point CORDIC (`H^3 x T^2`) lives in Rust (`src/cordic.rs`) for addressing, trie matching, eviction, and `DiskSurrealSink` persistence; MLX executes tensor math on Metal.

## Building & Testing

### Prerequisites
* Rust toolchain (`cargo`)
* Native MLX **0.32.5** SDK under `vendor/mlx` (or `MLX_ROOT`) when building with `--features rt-mlx`

### Unit & Native Test Suites

```bash
# Rust rt:: unit + scheduler + stores tests
cargo test --features "rt-engine rt-mlx rt-stores" --lib rt::

# Native C++ ASan + UBSan suite (8 binaries)
native/rt/tests/run_tests.sh

# Native MLX executor test (ASan + UBSan)
native/rt/tests/run_mlx_tests.sh

# Persistent KV store gate (ephemeral SurrealDB)
scripts/rt_stores_gate.sh
```

### Running & Profiling on a Reference Checkpoint

```bash
# Single-prompt E2E generation
cargo run --release --example rt_generate --features "rt-engine rt-mlx" -- \
  ~/models/Qwen3.6Cyber --max-new 32 "Explain why paged KV caching matters."

# Step-level GPU/host profile
RT_MLX_PROFILE=1 cargo run --release --example rt_v3_gates --features "rt-engine rt-mlx" -- \
  profile ~/models/Qwen3.6Cyber
```

## Design Documents

* [RUNTIME_SPLIT_DESIGN.md](docs/RUNTIME_SPLIT_DESIGN.md) — Rust scheduler / C++ engine boundary
* [RT_UNIFIED_RUNTIME_DESIGN.md](docs/RT_UNIFIED_RUNTIME_DESIGN.md) — Unified runtime and operator-graph roadmap
* [RT_ABI_V3_DESIGN.md](docs/RT_ABI_V3_DESIGN.md) — ABI v3 (`rt_embed_span`, `rt_injection`, resident pools, lazy page assignment)
* [RT_MOE_E2E_DESIGN.md](docs/RT_MOE_E2E_DESIGN.md) — Model-agnostic Hybrid Gated Delta Net + MoE executor design & reference checkpoint ledger
* [RT_SCHEDULER_DESIGN.md](docs/RT_SCHEDULER_DESIGN.md) — Synchronous scheduler core and Tokio driver
* [RT_STORES_INTEGRATION_DESIGN.md](docs/RT_STORES_INTEGRATION_DESIGN.md) — SurrealDB, FlatBuffers, and SQLite persistence
* [RT_CONTEXT_TRIE_DESIGN.md](docs/RT_CONTEXT_TRIE_DESIGN.md) — Recurrent context relational typed graph trie
* [NEXT_STEPS.md](docs/NEXT_STEPS.md) — Current v2/v3 milestone log
