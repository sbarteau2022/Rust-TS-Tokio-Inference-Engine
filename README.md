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
  ├── golden_step.rs       ──► Fixed-point golden-rotation phase step, forced odd so phase addresses cannot alias within a period
  ├── free_address.rs      ──► Exact integer hyperbolic addresses: reduced words in a free, cusp-free subgroup of SL(2,Z), checked i128, integer distance key
  ├── predict/          ──► Prediction operator (feature rt-predict, off until QUALIFIED): conviction law, Q32.31 projection, decode adapter, operator + caps, FlatBuffers receipts, Elle parity, ts-rs display types; not wired yet
  └── store/               ──► Persistent KV tier (SurrealDB + FlatBuffers schema/kv_blob.fbs + SQLite receipts)
  │
  ▼  C ABI v3 (rt_abi.h / src/rt/abi.rs — typed structs only, zero JSON in C++)
C++ / Metal Execution Engine (native/rt/)
  ├── rt_engine.cpp             ──► Ticketed async worker, plan validation, SHA-256 step receipts
  ├── rt_page_pool.cpp          ──► Generation-tagged GPU-resident KV PagePool
  ├── rt_snapshot_store.cpp     ──► Generation-tagged GPU-resident recurrent SnapshotStore
  ├── rt_embed_pool.cpp         ──► GPU-resident EmbedPool for ABI v3 rt_embed_span splices
  ├── rt_mlx_model_executor.cpp ──► Real-weight MLX 0.32.5 executor (native bfloat16, mx::compile, GPU argmax, draft_count > 0 + GdnReplay rollback)
  ├── rt_paged_sdpa.cpp         ──► S1 paged decode attention (default): MLX vector SDPA kernels reading the PagePool via the block table; S1V grouped verify (opt-in)
  ├── rt_metal4_tensorops.mm    ──► Metal 4.1 MTLTensor (int4 + FP8 E8M0) & NAX kernels (matmul2d, MoE SwiGLU-in-registers, Split-KV, chunkwise GDN; exposed via rust_server::rt::metal4)
  └── rt_reference_executor.cpp ──► Deterministic CPU reference oracle for unit/contract tests
```

## Model-Agnostic Execution Policy

* **Layer-primitive dispatch:** Every layer dispatches solely on `rt_layer_desc::kind` (`RT_LAYER_FULL_ATTENTION`, `RT_LAYER_GATED_DELTA`, `RT_LAYER_SLIDING_ATTENTION`, `RT_LAYER_MAMBA2`) and `rt_layer_desc::mlp_kind` (`RT_MLP_MOE`, `RT_MLP_DENSE`, `RT_MLP_NONE`) over `RT_TENSORS_SAFETENSORS_V1`.
* **Native `bfloat16` (`RT_MODE_FAST`):** Quantized `scales`/`biases`, norm weights, `conv1d.weight`, embeddings, and all mixer/MoE activations run natively in `bfloat16` (with `A_log`, `dt_bias`, and gated-delta decay math kept in `float32`).
* **Exact attention parity & gated ablations:** Default attention (`mx::fast::scaled_dot_product_attention`) attends to all eligible causal/windowed keys in `PagePool`; Metal 4.1 `int4 + FP8 E8M0` and approximate paths remain explicitly gated until end-to-end qualification (`docs/RT_FORWARD_PASS_POLICY.md`).
* **Paged decode attention (S1, default; `RT_MLX_PAGED_METAL=0` selects the old gather path):** `native/rt/rt_paged_sdpa.cpp` ports MLX 0.32.5's `sdpa_vector` / `sdpa_vector_2pass` kernels with only the K/V address function changed, and mirrors MLX's kernel/`blocks` routing, so decode and short verify (`L ≤ 8`, `L·gqa ≤ 32`) read the paged pool directly instead of gather + concatenate. It is bitwise equal to the gather path: U-BIT 276/276 (`native/rt/tests/run_paged_decode_tests.sh`) and E-ID on 12 real prompts up to 32k context (`examples/rt_s1_gates.rs`). Admitted decode step: 22.40 → 15.77 ms at 8k (1.42×), 59.30 → 19.74 ms at 32k (3.00×). At kernel level, S1-opt C1 (compile-time page size, hoisted lane base, 32-bit offsets; bitwise-safe) brought the 32k chain32 ratio to resident SDPA from 2.22× to a median 1.11× (certified baseline, LIVE-MEASURED; `evidence/rt-s1-opt/CERTIFICATION.md`, gates `scripts/frontier/s1opt_gates.sh`). The ≤1.10 gate sits at the boundary and the adversarial audit stays open. Prefill chunks keep the gather path (copy is about 3% of a 2048-row chunk). The old serial paged kernel (Arm C) is removed.
* **Paged verify (S1V, opt-in `RT_MLX_PAGED_VERIFY=1`):** verify steps with 5–16 rows run as causal row groups of `min(8, 32/gqa)` rows through the same kernel. Each group is bitwise equal to MLX on its sub-problem (U-V 40/40). The 9-row verify step is 8.5% faster at 32k. The engine-level tolerance gate (E-V) failed as preregistered: the only token divergences are exact or one-ULP bf16 ties, and arm B's own verify-vs-decode logit gap (median NRMSE 0.055) exceeds the 2e-3 floor. `RT_MLX_PROFILE=1` lines report per-step attention modes (`attn_paged` / `attn_gather` / `attn_foscar` / `attn_paged_verify`).
* **Speculative-draft pages:** plans must give `ceil((context + query + drafts) / page_tokens)` pages; accepted drafts commit K/V (fixed 2026-11-29; previously an out-of-bounds block-table read).
* **Compiled fusion & zero-logit decode:** Hot elementwise/activation chains (`silu`, `swiglu`, `sig_mul`, and gated-delta decay/beta) are compiled via `mx::compile(..., shapeless=true)`. Greedy decoding runs `mx::argmax` on-GPU (`4` bytes/step host output).
* **Speculative verification (`GdnReplay`):** `MlxModelExecutor` supports `draft_count > 0` parallel verification (`L = query_len + D_draft`), partial KV slice writeback, and exact `GdnReplay` state rollback across `RT_LAYER_GATED_DELTA` layers.
* **Hyperbolic & persistent boundary:** `Q32.31` fixed-point CORDIC (`H^3 x T^2`) and fail-closed active-inference selection live in Rust (`src/cordic.rs`, `src/rt/active_inference.rs`) for addressing, trie matching, eviction, and `DiskSurrealSink` persistence and the B1 SSD KV tier (`SsdSink`/`SsdTier`).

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

# S1 paged decode: U-BIT (bitwise vs MLX SDPA; add --quick for a short grid)
native/rt/tests/run_paged_decode_tests.sh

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

# S1 E-ID (bitwise B vs S1 traces) and gate T (engine decode timing, AC power + quiet machine)
RT_MLX_PAGED_METAL=0 cargo run --release --example rt_s1_gates --features "rt-engine rt-mlx" -- trace ~/models/Qwen3.6Cyber B_short short
RT_MLX_PAGED_METAL=1 cargo run --release --example rt_s1_gates --features "rt-engine rt-mlx" -- trace ~/models/Qwen3.6Cyber S1_short short
cargo run --release --example rt_s1_gates --features "rt-engine rt-mlx" -- compare B_short S1_short
native/rt/tests/run_s1_timing.sh
native/rt/tests/run_s1_kernel_bench.sh          # H-S1a kernel level
native/rt/tests/run_s1v_timing.sh               # S1V verify timing (T-V)

# B1 SSD KV tier gates (content-addressed page files on local SSD; store root $RT_KV_SSD_ROOT, default db/rt-kv-ssd; workers $RT_KV_SSD_WORKERS)
scripts/frontier/b1_gates.sh suite     # then: eid | corrupt | sched | restore (restore needs a quiet machine; prints ratio=); cap: $RT_KV_SSD_MAX_BYTES
cargo run --release --example rt_b1_gates --features "rt-engine rt-mlx rt-stores" -- restore ~/models/Qwen3.6Cyber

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
* [RT_B1_SSD_KV_TIER.md](docs/RT_B1_SSD_KV_TIER.md) — B1 SSD KV tier: content-addressed page files, write-behind sink, SurrealDB-free parallel prefix restore
* [RT_CONTEXT_TRIE_DESIGN.md](docs/RT_CONTEXT_TRIE_DESIGN.md), [RT_CONTEXT_TRIE_PLACEMENT_PREREGISTRATION.md](docs/RT_CONTEXT_TRIE_PLACEMENT_PREREGISTRATION.md), & [RT_CONTEXT_TRIE_AUDIT.md](docs/RT_CONTEXT_TRIE_AUDIT.md) — Recurrent context typed trie and placement audit
* [RT_Q3231_BOUNDARY_RECONSIDER.md](docs/RT_Q3231_BOUNDARY_RECONSIDER.md) — `Q32.31` fixed-point boundary analysis
* [RT_MASTER_DESIGN_SPEC.md](docs/RT_MASTER_DESIGN_SPEC.md) — Master design spec and server-first roadmap (S0–S7)
* [RT_S1_PAGED_DECODE_DESIGN.md](docs/RT_S1_PAGED_DECODE_DESIGN.md) & [RT_S1_PAGED_DECODE_PREREGISTRATION.md](docs/RT_S1_PAGED_DECODE_PREREGISTRATION.md) — S1 paged decode attention
* [RT_METAL4_SPLITKV_THROUGHPUT_PREREGISTRATION.md](docs/RT_METAL4_SPLITKV_THROUGHPUT_PREREGISTRATION.md) — Metal 4.1 Split-KV throughput (H1 falsified, run 20261129T212719Z)
* [RT_EXACT_INTEGER_GEOMETRY_DESIGN.md](docs/RT_EXACT_INTEGER_GEOMETRY_DESIGN.md) — Exact integer hyperbolic addressing on a free subgroup of SL(2,Z) (design + preregistration v1.0.0, Amendment A1)
* [NEXT_STEPS.md](docs/NEXT_STEPS.md) — Current v2/v3 milestone log
* [prediction-operator/DESIGN.md](docs/prediction-operator/DESIGN.md) — Prediction operator (PROPOSED, frozen contract): conviction κ as the de-risk observer of the unified MTP / speculative-decode loop (G0 governor + Meta Automaton gate), Elle parity, `ts-rs` bindings; Amendment A1 (2026-12-08) reconciles it with the Kappa Automaton amendment: deviation-scale observation, ρ̂ report gate, reserved seam-κ tag, typed FlatBuffers receipts. Not implemented


## B4 scheduler policy (COMPONENT-TESTED)

- `src/rt/b4_policy.rs`: VelServe-style calibration as pure functions (Eq. 1 fit, eta, f_min, rank statistic Q, N*, `calibrate`). Not clock-driven; decisions use integer microseconds and ppm.
- `SchedulerCore::set_budget_override`: optional calibrated per-step token budget (default off).
- `SchedulerCore::set_recurrent_budget_chunks`: budget-sized, page-aligned recurrent prefill chunks (default off).
- `b4_candidate` in the scheduler tests enables both; the replay gate measures it against the baseline (simulated, integer cost model calibrated to measured engine numbers; no GPU).

## B2 owned hot path (C1, 2026-11-30)
The MLX executor writes committed K/V rows and GDN state straight into the persistent PagePool / SnapshotStore rows after the step's single eval (no pool re-formation). LIVE-MEASURED, paired runs: decode writeback 1.5 ms -> 0.5 ms, step_ms -4 to -6 percent at 8k and -3.5 percent at 32k, 2048-token prefill writeback 41-85 ms -> 1-6 ms; E-ID bitwise vs the old path. Does not reach the 0.3 ms writeback target (memory-bandwidth floor of the GDN state copy). See `docs/RT_B2_OWNED_HOTPATH.md`; `RT_HOST_WRITEBACK_OFF=1` restores the old writeback for A/B.

B2 C2 (2026-11-30): decode graph nodes 2,973 -> 2,213 (-25.6 percent), host_cpu -5.8 percent, paired step ratio 0.971, bitwise E-ID and verify. See `docs/RT_B2_OWNED_HOTPATH.md`.

### M6 storage-policy headroom (round 1, COMPONENT-TESTED simulation)
`src/rt/m6_policy_sim.rs` is a deterministic GPU-free replay of agent workloads (tool loops, shared documents, idle gaps) against a fixed page pool with arms H0 (leaf-LRU), S0 (session-aware), ORACLE-leaf (ceiling) and INF (floor). Run `scripts/bench/m6_policy_headroom.sh`; results, the pre-stated GO/NO-GO rule, verdict and closed-form bounds are in `evidence/rt-m6/HEADROOM.md`. No eviction policy is implemented yet.

### M6 round 2 (storage policy, COMPONENT-TESTED simulation)
Preregistered (`evidence/rt-m6/PREREG_R2.md`) concurrent-working-set gate (pressure 2.3-3.0x on 10 fresh seeds), relative-spread criterion and a hazard-correct ladder in `src/rt/m6_r2_sim.rs`: headroom GO (6,040 bp), S0' beats H0 (+42 %), R1 beats S0' (+10 %, borderline), R1H (hyperbolic) fails; a 16 GiB SSD tier absorbs most of the policy gain. Crossover: eviction matters only above ~82 / 23 / 6 concurrent sessions at 8k / 32k / 128k. Full tables in `evidence/rt-m6/HEADROOM_R2.md`. Round 1 is unchanged.

## M1 row-invariance (cycle 1)

`evidence/rt-m1/ROW_SHARING.md` (LIVE-MEASURED): `rt::paged_sdpa_rows` and `rt::qmv_rows` are bitwise row-invariant for M = 1..32 (not wired into the engine), but sharing the KV / weight read does not amortize cost on this hardware (attention is bound by per-row simd issue, not bandwidth). Diagnostic: `evidence/rt-m1/ROW_INVARIANCE.md`.

### M6 round 3 (spill cost, COMPONENT-TESTED simulation)
Charges the SSD spill tier for its writes (device queue on an engine-busy clock, measured write speed 6.4-9.0 GB/s, endurance against 600 TBW) in `src/rt/m6_r2_sim.rs` (`SpillCfg`/`replay3`; `replay2` unchanged). Result (`evidence/rt-m6/SPILL_COST_R3.md`): the 80 % prefill cut survives the bandwidth charge (80.5 % H0, 80.9 % S0') but spill-all writes 0.78 TiB per busy hour and burns a 600 TBW drive in 29 days of saturated load; admissible spill rate for a 3-year life is 6.3 MB/s / duty cycle, about 9 % of S0' evictions at 24/7. Chain-closed capped spill keeps 46-74 % of the gain for 15-48 % of the bytes; value ranking adds nothing over a first-come cap; a 64 GiB write-once tier reaches the no-eviction floor with 0.21 TiB per trace.
`src/rt/m6_hazard.rs` + `SchedulerCore::set_session_policy` put S0' (hazard-correct, session-aware leaf-first eviction) and the chain-closed budgeted spill rule into the real scheduler behind a default-OFF flag (flag off reproduces LRU exactly; no production caller yet; driver must `drain_spills` before `engine.run`). R1 and R1H are not implemented.

## Golden-step phase addressing (COMPONENT-TESTED, 2026-12-07)

`src/rt/golden_step.rs` closes the aliasing hole for fixed-point golden-rotation phases. The twister schedule `theta_t = 2*pi*frac(t*phi)` quantizes to an integer increment `D = round(phi^-1 * 2^B)` in a `B`-bit phase register, so the orbit is periodic with period `2^B / gcd(D, 2^B)`. That gcd is 1 exactly when `D` is odd, and then `t -> t*D mod 2^B` is a bijection: no two steps below `2^B` share an address. An even `D` collapses the period and makes distant steps collide exactly, which the SurrealDB schema cannot catch (`atom_address_revision_unique` is keyed by atom, not address).

`golden_step(bits)` forces the increment odd; `GoldenPhase<BITS>` advances with a masked add and `retreat()` is its exact inverse. Measured: at `B = 31` and `B = 32` the natural rounding is already odd (`1_327_217_885` and `2_654_435_769`), so this is defence in depth rather than a repair, and a test fails loudly if either constant ever rounds even. Not wired to a production caller yet. Do **not** apply the odd-forcing to TPPE's `omega_f = 0.1` / `omega_s = 0.05` schedule: its periods are already 1,024x and 2,048x the 262,144-token context, and forcing odd would worsen the frequency error tenfold.

Run `cargo test golden_step` (6 tests). Verified 2026-12-07 on macOS arm64, rustc 1.100.1: the default-feature `cargo test` suite ran 213 tests, 209 passed, 4 ignored (the M6 report generators). The `rt-mlx` / `rt-stores` suite was not run here; it needs the MLX SDK and SurrealDB.

## Exact integer hyperbolic addressing (COMPONENT-TESTED, 2026-12-08; Amendment A1)

`src/rt/free_address.rs` gives trie nodes exact integer hyperbolic addresses with no fixed-point real format. Addresses are reduced words in the free subgroup of SL(2,Z) generated by `X = [[5,2],[2,1]]` and `Y = [[1,2],[2,5]]` (the products `AB` and `BA` of Sanov's generators), so distinct words are guaranteed distinct matrices: addresses cannot alias. This subgroup contains no parabolic element, so displacement grows linearly with tree depth on every path the child codec emits: exactly 3.525 per level along the first-child chain, and at least that on every path tested. That is unlike the saturating radius in `ctx_trie.rs`. Children use a self-delimiting code, so any fan-out works and adding a child never changes an existing address. Matrices are derived on demand in checked `i128`, fail closed on overflow, and can only be built from the generators, so every one has determinant 1. Distance is ranked by the exact integer key `||g^-1 h||_F^2 = 2 cosh d`, which needs no floating point; the shared prefix cancels exactly, so the key's size depends on tree distance, not depth (about 25 letters of tree distance fit the `u128` key).

Amendment A1 (Codex review of PR #5): the first version used Sanov's generators `[[1,2],[0,1]]` and `[[1,0],[2,1]]` directly. Their group has cusps, so the first-child chain moved only logarithmically (`2 asinh n`), and the preregistered gate H7 measured the maximum over all words and could not detect it. The generators were switched, H9 (displacement on paths the codec emits) and H10 (no parabolic elements) were added, and `Mat2` construction was made private, with `inverse()` rejecting non-unimodular input. Design, preregistration and amendment: `docs/RT_EXACT_INTEGER_GEOMETRY_DESIGN.md`.

Run `cargo test free_address` (11 tests). Verified 2026-12-08 on macOS arm64, rustc 1.100.1, at commit `0dddeb2`: `cargo test free_address` 11/11 passed, and the default-feature `cargo test` suite ran 224 tests, 220 passed, 4 ignored (the M6 report generators). Standalone `rustc --test` (rustc 1.97.0) also passed 11/11. Restoring the cusped generators fails H9 and H10, and disabling the determinant check fails its test. Not wired into `ctx_trie`: that needs a new `GEOMETRY_VERSION`, a dated amendment to the frozen trie preregistration, and sign-off. Hyperbolic plane only; hyperbolic 3-space via SL(2,Z[i]) is not implemented.

## Prediction operator, step 1: conviction law and Q32.31 projection (COMPONENT-TESTED, 2026-12-08)

`src/rt/predict/` (Cargo feature `rt-predict`, off by default) starts the prediction operator specified in `docs/prediction-operator/DESIGN.md` (v1.0.0 + Amendment A1). Step 1 of its implementation order is built: `law.rs` holds the frozen conviction law `CONV_DEF = "asym_logodds_v1"` (`z' = (1 - rho) z + w * impulse`, strain impulse `phi^2` times the recovery impulse), and `fixed.rs` holds the Q32.31 control projection (`z_q`, `kappa_q` via the existing hyperbolic CORDIC `exp_neg`, `status_q`). Control decisions may use only the Q32.31 values; f64 kappa is report-only. The canonical constants string is built from the constants themselves, so changing any constant breaks its frozen SHA-256 digest.

Run `cargo test --features rt-predict predict` (12 tests: gates P-C1 to P-C4). Verified 2026-12-08 on macOS arm64, rustc 1.100.1: 12/12 passed. Every anchor in design section 5.3 reproduces, bit-exact where the design says so. The `kappa_q` error over 10,001 points on `[-3, 1.146]` is at most `8.6e-10` (bound `2^-28 = 3.7e-9`), and status agrees at every point. Five mutations each fail at least one gate: rho `0.10 -> 0.11`, symmetric impulses, `CHARGED_Z_Q` off by one, the `kappa_q` branch swapped, and the leak reassociated as `z - rho z`. Full suites: default `cargo test` 220 passed, 4 ignored; `cargo test --features rt-predict` 232 passed, 4 ignored. Not built: the observation adapter (`spec_accept_dev_v2`), the operator and caps, FlatBuffers receipts, Elle parity fixtures, and wiring into the loop. No throughput claim.

## Prediction operator, step 2: observation adapter and Elle parity (COMPONENT-TESTED, 2026-12-08; Amendment A2)

`src/rt/predict/observe.rs` adds the shared observation core (`observe_return`, Elle's `observeCycle` once the return is known) and the decode loop's adapter `spec_accept_dev_v2`. Each completed verify step with `D` drafted tokens and `A` accepted gives the rate `q = A/D`. The first observation only sets the level `mu`. After that the prediction error `e = q - mu` drives one step of the conviction law, weighted by `|e|` against a running deviation scale. `D = 0` and counts outside `0 <= A <= D <= 16` are skipped without changing state. The decode path has no price, quantity or trim field (Amendment A1.1).

Elle parity (gate P-E1) is test-only. `scripts/predict/gen_elle_vectors.mjs` imports Elle's unmodified `recovery.ts` and `conviction.ts` (elle-worker `58b1ee93`, sha256 pinned in the fixture header) and drives them over a 408-case step grid and 1,200 seeded price paths, 200 of them trends that reach Strained and Charged. It writes `fixtures/predict/elle_conviction_v1.txt` as hex-bit text, no JSON. Regenerating is byte-identical. `src/rt/predict/elle_parity.rs` replays every record through the same Rust law.

Run `cargo test --features rt-predict predict` (24 tests: P-C1 to P-C4, P-C6, P-E1). Verified 2026-12-08 on macOS arm64, rustc 1.100.1, Node v26.0.0: 24/24 passed.

Bitwise on all 18,310 observations, 1,196 replays and 17,775 replay bars (1,601 Strained, 1,410 Charged):
- the step grid;
- `z`, step count, scale and previous price;
- status;
- every trim;
- every replay summary.

f64 kappa is not bitwise. It is identical on 95.5% of records, 1 ulp apart on 3.2% and 2 ulp apart on 1.3%. The cause is libm, not the port: V8's `Math.exp` and Apple's `exp` differ by 1 ulp, and that gap passes through `1 + e` and the reciprocal. A pinned test shows V8's `exp` value run through Rust's arithmetic reproduces Elle's kappa exactly. Amendment A2 (owner sign-off) sets the kappa and target-fraction bound to 2 ulp and makes trim parity unconditional. Control never uses f64 kappa (law L9).

Mutation checks:
- Caught: Wilder window 22 to 21; first observation taking a step; invalid prices overwriting the previous price; seeding only on a zero scale.
- Equivalent, so not caught, and safe: zero error counted as a strain (the weight is 0, so direction has no effect); a second weight cap (the law already clamps to [0, 1]).

Not built: the operator and caps, FlatBuffers receipts, live Elle D1 replay (P-E2), and wiring into the loop.

## Prediction operator, step 3: operator, caps and receipts (COMPONENT-TESTED, 2026-12-08)

`src/rt/predict/operator.rs` is the operator itself.
- **State and lifecycle.** It keeps state per (sequence, proposer key) in a `BTreeMap`, with no clock and no RNG. State is fresh at `admit` and dropped at `release`.
- **Caps.** Each observation turns draft acceptance into de-risk-only caps on speculation depth and MTP lanes: `cap = max(1, floor(base * min(kappa_q, 1/2) / (1/2)))`. Caps come from the Q32.31 kappa only, equal the base while kappa >= 1/2, and shrink in proportion below that.
- **Validation and skips.** `l_base` must be in `1..=16`. No drafts, invalid counts, cancels and rollback failures are skipped without touching state.

`src/rt/predict/receipts.rs` writes one typed FlatBuffers receipt per observe or skip (`schema/predict_receipt.fbs`, file id `RTPR`; Amendment A1.5, no JSON). Every field is always written in a fixed order, and `receipt_digest` is SHA-256 of the bytes. The local log stores `u32 length | bytes | digest` records and refuses to load on any digest mismatch or truncation. The operator has no clock, so the caller measures `operator_ns` and passes it in.

Run `cargo test --features rt-predict predict` (38 tests: P-C1 to P-C7, P-E1). Verified 2026-12-08 on macOS arm64, rustc 1.100.1: 38/38 passed.

P-C5 (laws):
- L1, L2: caps stay in `1..=base` over the whole kappa range, for every base.
- L3: one observation from neutral cuts at most `ceil(0.149 * base)`. Adversarial streams reached Strained 1,309 times, never fewer than 7 observations after z >= 0.
- L9: at 7,102 boundary z values where f64 kappa would round to a different cap, the operator followed Q32.31 every time.
- L12: under the pooled key, swapping proposer labels gives identical readings.
- L14: absent or released state means cap = base.
- R3: a proposer that fails every time is not driven to Strained (min z -0.86). Kappa reads deterioration relative to the proposer's own history, as the design states.

P-C7 (receipts):
- The same 4,000-step stream produces identical receipt bytes and digests; a different stream does not.
- Every field round-trips.
- A pinned golden digest guards the encoding.

Mutation checks: eight mutations, all caught. They are: the L2 floor removed, the cap allowed above base, release keeping state, a skip resetting state, invalid counts misreported, a receipt field dropped, the log ignoring digests, and caps computed from f64 kappa.

Not built: live Elle D1 replay (P-E2), the `src/rt/gate` automaton port, ts-rs bindings, and wiring into the scheduler.

## Prediction operator, step 4: TypeScript display types (COMPONENT-TESTED, 2026-12-08; TS 7.1 on RC only)

`src/rt/predict/bindings.rs` (Cargo feature `ts-bindings`, dev-only; `ts-rs = "=12.0.1"`) generates TypeScript declarations for `Status`, `SkipReason`, `Direction`, `Bases`, `DefTags`, `ConvState`, `Reading`, `ObservationReceipt` and `ElleParityRecord` into `bindings/prediction-operator/`. Those files are committed.

Logic stays in Rust. These are display types, not a storage format; receipts are stored as FlatBuffers. Following design section 11:
- every 64-bit id, observation count and Q32.31 raw value is a decimal string, because JavaScript numbers lose integers above 2^53;
- f64 report values are numbers;
- keys and digests are lowercase hex;
- enums are string unions.

`cargo test --features ts-bindings export_bindings` fails if the committed files differ from what the Rust types generate. `RT_TS_BINDINGS_UPDATE=1` rewrites them.

`scripts/predict/check_bindings.sh <tsc>...` type-checks the bindings under `--strict`. `consumer.ts` uses every type and must compile; `must_fail.ts` must be rejected. Verified 2026-12-08: TypeScript 7.1.1-rc, 5.8.3 (Elle's range) and 5.0.4 (elle-worker's range) each compile the consumer and reject the negative file with 3 errors. TypeScript 7.1 has no final release yet (latest stable 7.0.2), so the 7.1 result is on the release candidate and must be rerun on 7.1 GA.

Gate P-C8: 3 tests pass (bindings current, shapes follow the rules, 64-bit values exact through conversion). Mutation checks, all caught: a field widened to `u64` (would emit `bigint`), a hand-edited committed file, the status union losing its snake_case names.

## Twister stability A/B: resonance versus per-step amplification (COMPONENT-TESTED, synthetic, 2026-12-08)

`docs/RT_TWISTER_STABILITY_AB.md` (preregistered before code) tests why the twister update `S' = R(θ)[S + b(v − R(θ)ᵀSk)kᵀ]` grows under golden-angle schedules. H-R: harmonic resonance over the rotation period. H-P: per-step amplification, since the gain along k is `|e^{iθ} − K

**Amendment A2** (preregistered, fresh seeds) adds isotropic suppression `S ← (1 − ρ)S`. Verdict: the owner framing is **supported in its conditional form**. The growth rate obeys `λ_ρ = max(0, λ₀ + ln(1 − ρ))` to the fifth decimal. When bounded, the state stays alive: it fluctuates in a finite band and never diverges or decays to zero. Sustained amplitude rises toward the band edge. The edge of net growth is where `Λ(θ) = E_K[½ ln(1 − 2K cos θ + K²)]` crosses zero (≈ 73.9°), and Λ predicts the coherent-key growth rate (77°: 0.02467 predicted, 0.02471 measured). The price is that backward iteration amplifies by `(1 − ρ)^{−1}` per step, so forward iteration is forced. Report: `cargo test --release twister_ab_a2_report -- --ignored --nocapture`.|` and exceeds 1 when `cos θ < K/2`. Code: `src/rt/twister_ab.rs` (test-only). The lemma tests always run; the A/B report is `cargo test --release twister_ab_report -- --ignored --nocapture`, about 23 s.

The verdict under the frozen rules is **MIXED** (`evidence/rt-twister-ab/RESULTS.md`).
- **Resonance as the cause is refuted.** There is no lift inside the band, even with an exact period and a perfectly coherent key. Shuffling the same angles never collapses the lift.
- **Per-step amplification is necessary but not sufficient as stated.** With correlated keys, the golden ordering *suppresses* growth by 23–58% relative to shuffled angles. Net growth starts between 70° and 75°, later than the 66.4° where amplification first becomes possible.

The refined edge criterion `E_K[ln|e^{iθ} − K|] > 0` is post-hoc and needs a preregistered amendment. Synthetic inputs only; real GDN captures need a recapture on the main Mac.

## Bounded twister reference operator (2026-12-08; preregistered gate B4 failed)

`src/rt/twister.rs` is a formula-exact f64 reference (d = 16) of the bounded twister from `docs/RT_TWISTER_BOUNDED_DESIGN.md`, preregistered before code: `S' = (1 − ρ) R(θ)[S + b(v − R(θ)ᵀSk)kᵀ]`. θ is a constant state-transport angle with negative mean log gain (45°); ρ = 0.02 is an isotropic leak; `inverse()` is exact per step. It is not a Metal kernel and not wired.

Gates: `cargo test rt::twister` (always-on: exact inverse, leak refusal, angle check) and `cargo test --release twister_bounded_report -- --ignored --nocapture`. Results are in `evidence/rt-twister-bounded/RESULTS.md`.
- **Bounded:** yes (B1).
- **Information loss:** 0.48 bits lost per step against GDN's 1.33, p99 0.53 against 5.84 (B2).
- **Reversibility:** a 64-step round trip is 1.3e7× more exact than GDN (B3).
- **Retention: FAILED.** Recall cosine is 0.882 of GDN's at matched decay, against the ≥ 0.9 gate (B4). The verdict is **not passed as preregistered**.

Trading margin for recall with a smaller θ needs a dated amendment.

**Bounded twister, Amendment A1 (PASSED, 2026-12-08).** A1 was preregistered after an adversarial audit (`evidence/rt-twister-bounded/AUDIT.md`) and runs on fresh seeds: `cargo test --release twister_a1_report -- --ignored --nocapture`. It passed at **θ\* = 30°** (invertibility margin sin θ = 0.5).
- **Recall:** retention stays within 6% of GDN on the bootstrap lower bound (≥ 0.941) across light to saturated load and weak to strong writes.
- **Reversibility:** the 64-step round trip matches GDN at machine precision where GDN is well conditioned, and stays exact where GDN degenerates.
- **Information loss:** at most 1.03 bits per step for any K, while GDN is unbounded as K → 1.

The 45° v1.0.0 failure reproduces on fresh seeds and stays recorded. An always-on test checks that each step is a contraction with norm 1 − ρ. Results: `evidence/rt-twister-bounded/RESULTS.md`.
