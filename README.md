---
title: "Rust Server — Apple native kernel compiler and runtime"
document_type: "implementation"
version: "1.44.0"
date: "2026-10-23T21:27:14.641Z"
implementation_date: null
author: "Codex for Stewart Barteau"
reviewers: []
status: "draft"
related_files:
  - path: ".gitignore"
    lines: "1-9"
    role: "config"
  - path: "Cargo.lock"
    lines: "1-1148"
    role: "config"
  - path: "Cargo.toml"
    lines: "1-106"
    role: "config"
  - path: "backend/rapid_worker.py"
    lines: "1-165"
    role: "primary"
  - path: "build.rs"
    lines: "1-64"
    role: "primary"
  - path: "examples/native_automaton_smoke.rs"
    lines: "1-394"
    role: "primary"
  - path: "examples/native_device_pressure.rs"
    lines: "1-196"
    role: "primary"
  - path: "examples/native_device_reference.rs"
    lines: "1-166"
    role: "primary"
  - path: "examples/native_discriminators.rs"
    lines: "1-145"
    role: "primary"
  - path: "examples/native_hidden_smoke.rs"
    lines: "1-170"
    role: "primary"
  - path: "examples/native_mtp_automaton_smoke.rs"
    lines: "1-262"
    role: "primary"
  - path: "examples/native_mtp_bench.rs"
    lines: "1-130"
    role: "primary"
  - path: "examples/native_mtp_decode_smoke.rs"
    lines: "1-160"
    role: "primary"
  - path: "examples/native_mtp_scheduler_bench.rs"
    lines: "1-264"
    role: "primary"
  - path: "examples/native_mtp_scheduler_smoke.rs"
    lines: "1-155"
    role: "primary"
  - path: "examples/native_mtp_smoke.rs"
    lines: "1-186"
    role: "primary"
  - path: "examples/native_physical_batch.rs"
    lines: "1-232"
    role: "primary"
  - path: "examples/native_seed_qualification.rs"
    lines: "1-271"
    role: "primary"
  - path: "examples/native_speculative_smoke.rs"
    lines: "1-370"
    role: "primary"
  - path: "examples/native_suite_reference.rs"
    lines: "1-198"
    role: "primary"
  - path: "examples/native_text_stream_smoke.rs"
    lines: "1-57"
    role: "primary"
  - path: "examples/stream_wire_fixture.rs"
    lines: "1-34"
    role: "primary"
  - path: "fixtures/atan2.amvk"
    lines: null
    role: "test"
  - path: "fixtures/cache-config-bench.json"
    lines: "1-13"
    role: "test"
  - path: "fixtures/cos.amvk"
    lines: null
    role: "test"
  - path: "fixtures/elementwise.amvk"
    lines: null
    role: "test"
  - path: "fixtures/native-choice-heldout.tsv"
    lines: "1-4"
    role: "test"
  - path: "fixtures/native-domain-heldout.tsv"
    lines: "1-24"
    role: "test"
  - path: "fixtures/native-heldout.tsv"
    lines: "1-16"
    role: "test"
  - path: "fixtures/native-interpretation-probes.tsv"
    lines: "1-4"
    role: "test"
  - path: "fixtures/native-model.path"
    lines: "1-1"
    role: "test"
  - path: "fixtures/native-speculative-prompts.tsv"
    lines: "1-4"
    role: "test"
  - path: "fixtures/qwen-prompts-long.json"
    lines: "1-4"
    role: "test"
  - path: "fixtures/qwen-prompts.json"
    lines: "1-6"
    role: "test"
  - path: "fixtures/qwen-serving-long.json"
    lines: "1-21"
    role: "test"
  - path: "fixtures/qwen-serving.json"
    lines: "1-21"
    role: "test"
  - path: "fixtures/rectangular.amvk"
    lines: null
    role: "test"
  - path: "fixtures/sin.amvk"
    lines: null
    role: "test"
  - path: "fixtures/square.amvk"
    lines: null
    role: "test"
  - path: "fixtures/stream-v1.amst"
    lines: null
    role: "test"
  - path: "fixtures/tanh.amvk"
    lines: null
    role: "test"
  - path: "judges/attention_identical_inputs.py"
    lines: "1-72"
    role: "test"
  - path: "judges/attention_profile.py"
    lines: "1-44"
    role: "test"
  - path: "judges/benchmark.py"
    lines: "1-51"
    role: "test"
  - path: "judges/cordic.py"
    lines: "1-30"
    role: "test"
  - path: "judges/dense_precision.cpp"
    lines: "1-21"
    role: "test"
  - path: "judges/device_abi.cpp"
    lines: "1-64"
    role: "test"
  - path: "judges/device_smoke_report.py"
    lines: "1-38"
    role: "test"
  - path: "judges/generate_cordic.py"
    lines: "1-44"
    role: "test"
  - path: "judges/http_controls_verify.py"
    lines: "1-140"
    role: "test"
  - path: "judges/layer_reference.py"
    lines: "1-185"
    role: "test"
  - path: "judges/macro.py"
    lines: "1-14"
    role: "test"
  - path: "judges/model_ab.py"
    lines: "1-93"
    role: "test"
  - path: "judges/native_batch_http.py"
    lines: "1-81"
    role: "test"
  - path: "judges/native_http_smoke.py"
    lines: "1-81"
    role: "test"
  - path: "judges/native_physical_http.py"
    lines: "1-93"
    role: "test"
  - path: "judges/native_seed_http.py"
    lines: "1-84"
    role: "test"
  - path: "judges/native_stream_disconnect.py"
    lines: "1-36"
    role: "test"
  - path: "judges/operator_reference.cpp"
    lines: "1-29"
    role: "test"
  - path: "judges/physical_throughput_verify.py"
    lines: "1-90"
    role: "test"
  - path: "judges/projection_reference.cpp"
    lines: "1-53"
    role: "test"
  - path: "judges/resources.py"
    lines: "1-35"
    role: "test"
  - path: "judges/run.py"
    lines: "1-241"
    role: "test"
  - path: "judges/speculative_report.py"
    lines: "1-74"
    role: "test"
  - path: "judges/state_table.cpp"
    lines: "1-21"
    role: "test"
  - path: "judges/suite_reference.py"
    lines: "1-248"
    role: "test"
  - path: "judges/test_attention_profile.py"
    lines: "1-51"
    role: "test"
  - path: "judges/test_device_smoke_report.py"
    lines: "1-26"
    role: "test"
  - path: "judges/test_layer_reference.py"
    lines: "1-56"
    role: "test"
  - path: "judges/test_speculative_report.py"
    lines: "1-34"
    role: "test"
  - path: "judges/test_suite_reference.py"
    lines: "1-107"
    role: "test"
  - path: "native/attention_reference.h"
    lines: "1-21"
    role: "primary"
  - path: "native/mlx_bridge.cpp"
    lines: "1-178"
    role: "primary"
  - path: "native/mlx_bridge.h"
    lines: "1-113"
    role: "primary"
  - path: "native/operator_probe.inc"
    lines: "1-28"
    role: "primary"
  - path: "native/operator_reference.h"
    lines: "1-58"
    role: "primary"
  - path: "native/projection_probe.inc"
    lines: "1-29"
    role: "primary"
  - path: "native/projection_reference.h"
    lines: "1-30"
    role: "primary"
  - path: "native/qwen_batch.inc"
    lines: "1-41"
    role: "primary"
  - path: "native/qwen_device.inc"
    lines: "1-63"
    role: "primary"
  - path: "native/qwen_model.inc"
    lines: "1-185"
    role: "primary"
  - path: "native/qwen_mtp.inc"
    lines: "1-55"
    role: "primary"
  - path: "native/state_table.h"
    lines: "1-38"
    role: "primary"
  - path: "native/telemetry.cpp"
    lines: "1-23"
    role: "primary"
  - path: "package-lock.json"
    lines: "1-1072"
    role: "config"
  - path: "package.json"
    lines: "1-21"
    role: "config"
  - path: "requirements-bench.txt"
    lines: "1-2"
    role: "config"
  - path: "run.sh"
    lines: "1-5"
    role: "primary"
  - path: "schema/stream.fbs"
    lines: "1-19"
    role: "primary"
  - path: "schema/trace.fbs"
    lines: "1-12"
    role: "primary"
  - path: "src/backend.rs"
    lines: "1-614"
    role: "primary"
  - path: "src/cache/drafts.rs"
    lines: "1-599"
    role: "primary"
  - path: "src/cache/mod.rs"
    lines: "1-1078"
    role: "primary"
  - path: "src/chain.rs"
    lines: "1-50"
    role: "primary"
  - path: "src/completion.rs"
    lines: "1-218"
    role: "primary"
  - path: "src/cordic.rs"
    lines: "1-204"
    role: "primary"
  - path: "src/cordic_tables.rs"
    lines: "1-102"
    role: "primary"
  - path: "src/execute.rs"
    lines: "1-122"
    role: "primary"
  - path: "src/gpu.rs"
    lines: "1-440"
    role: "primary"
  - path: "src/ir.rs"
    lines: "1-646"
    role: "primary"
  - path: "src/lib.rs"
    lines: "1-32"
    role: "primary"
  - path: "src/macro_bench.rs"
    lines: "1-81"
    role: "primary"
  - path: "src/main.rs"
    lines: "1-472"
    role: "primary"
  - path: "src/runtime.rs"
    lines: "1-366"
    role: "primary"
  - path: "src/sampled.rs"
    lines: "1-193"
    role: "primary"
  - path: "src/serving/batch_transaction.rs"
    lines: "1-591"
    role: "primary"
  - path: "src/serving/choices.rs"
    lines: "1-133"
    role: "primary"
  - path: "src/serving/completion_ledger.rs"
    lines: "1-100"
    role: "primary"
  - path: "src/serving/config.rs"
    lines: "1-51"
    role: "primary"
  - path: "src/serving/http.rs"
    lines: "1-685"
    role: "primary"
  - path: "src/serving/kv.rs"
    lines: "1-280"
    role: "primary"
  - path: "src/serving/mod.rs"
    lines: "1-119"
    role: "primary"
  - path: "src/serving/model_ir.rs"
    lines: "1-244"
    role: "primary"
  - path: "src/serving/native_automaton.rs"
    lines: "1-328"
    role: "primary"
  - path: "src/serving/native_boundary.rs"
    lines: "1-193"
    role: "primary"
  - path: "src/serving/native_device.rs"
    lines: "1-1046"
    role: "primary"
  - path: "src/serving/native_device_scheduler.rs"
    lines: "1-205"
    role: "primary"
  - path: "src/serving/native_device_smoke.rs"
    lines: "1-162"
    role: "primary"
  - path: "src/serving/native_diagnose.rs"
    lines: "1-104"
    role: "primary"
  - path: "src/serving/native_extended.rs"
    lines: "1-214"
    role: "primary"
  - path: "src/serving/native_http.rs"
    lines: "1-460"
    role: "primary"
  - path: "src/serving/native_ingestion.rs"
    lines: "1-272"
    role: "primary"
  - path: "src/serving/native_layer_reference.rs"
    lines: "1-93"
    role: "primary"
  - path: "src/serving/native_mlx.rs"
    lines: "1-950"
    role: "primary"
  - path: "src/serving/native_mtp.rs"
    lines: "1-468"
    role: "primary"
  - path: "src/serving/native_mtp_automaton.rs"
    lines: "1-207"
    role: "primary"
  - path: "src/serving/native_mtp_cli.rs"
    lines: "1-344"
    role: "primary"
  - path: "src/serving/native_mtp_decode.rs"
    lines: "1-275"
    role: "primary"
  - path: "src/serving/native_mtp_device.rs"
    lines: "1-438"
    role: "primary"
  - path: "src/serving/native_mtp_scheduler.rs"
    lines: "1-1057"
    role: "primary"
  - path: "src/serving/native_ops.rs"
    lines: "1-273"
    role: "primary"
  - path: "src/serving/native_qwen.rs"
    lines: "1-698"
    role: "primary"
  - path: "src/serving/native_reference.rs"
    lines: "1-100"
    role: "primary"
  - path: "src/serving/native_speculative.rs"
    lines: "1-391"
    role: "primary"
  - path: "src/serving/native_state.rs"
    lines: "1-194"
    role: "primary"
  - path: "src/serving/native_text_stream.rs"
    lines: "1-186"
    role: "primary"
  - path: "src/serving/native_tokenizer.rs"
    lines: "1-220"
    role: "primary"
  - path: "src/serving/qwen_tests.rs"
    lines: "1-570"
    role: "primary"
  - path: "src/serving/rapid.rs"
    lines: "1-265"
    role: "primary"
  - path: "src/serving/scheduler.rs"
    lines: "1-762"
    role: "primary"
  - path: "src/serving/stream_wire.rs"
    lines: "1-568"
    role: "primary"
  - path: "src/serving/weights.rs"
    lines: "1-395"
    role: "primary"
  - path: "src/stream_generated.rs"
    lines: "1-618"
    role: "primary"
  - path: "src/telemetry.rs"
    lines: "1-26"
    role: "primary"
  - path: "src/trace_generated.rs"
    lines: "1-1523"
    role: "primary"
  - path: "src/wire.rs"
    lines: "1-124"
    role: "primary"
  - path: "tests/adversarial.rs"
    lines: "1-456"
    role: "test"
  - path: "tests/async_completion.rs"
    lines: "1-192"
    role: "test"
  - path: "tests/cache_control.rs"
    lines: "1-419"
    role: "test"
  - path: "tests/cordic.rs"
    lines: "1-264"
    role: "test"
  - path: "tests/draft_admission.rs"
    lines: "1-475"
    role: "test"
  - path: "tests/fixed_point.rs"
    lines: "1-146"
    role: "test"
  - path: "tests/grid.rs"
    lines: "1-41"
    role: "test"
  - path: "tests/http.rs"
    lines: "1-345"
    role: "test"
  - path: "tests/native_execution.rs"
    lines: "1-486"
    role: "test"
  - path: "tests/native_mlx.rs"
    lines: "1-297"
    role: "test"
  - path: "tests/output_choices.rs"
    lines: "1-110"
    role: "test"
  - path: "tests/production_pipeline.rs"
    lines: "1-315"
    role: "test"
  - path: "tests/rapid_rpc.rs"
    lines: "1-76"
    role: "test"
  - path: "tests/resources.rs"
    lines: "1-341"
    role: "test"
  - path: "tests/serving.rs"
    lines: "1-577"
    role: "test"
  - path: "ts/generated/stream-wire/frame.ts"
    lines: "1-180"
    role: "primary"
  - path: "ts/generated/stream-wire/kind.ts"
    lines: "1-10"
    role: "primary"
  - path: "ts/generated/stream-wire/stop.ts"
    lines: "1-9"
    role: "primary"
  - path: "ts/generated/stream-wire.ts"
    lines: "1-7"
    role: "primary"
  - path: "ts/generated/stream.ts"
    lines: "1-5"
    role: "primary"
  - path: "ts/generated/trace.ts"
    lines: "1-5"
    role: "primary"
  - path: "ts/generated/wire/add.ts"
    lines: "1-68"
    role: "primary"
  - path: "ts/generated/wire/cordic.ts"
    lines: "1-78"
    role: "primary"
  - path: "ts/generated/wire/dot.ts"
    lines: "1-68"
    role: "primary"
  - path: "ts/generated/wire/load.ts"
    lines: "1-81"
    role: "primary"
  - path: "ts/generated/wire/op.ts"
    lines: "1-61"
    role: "primary"
  - path: "ts/generated/wire/operation.ts"
    lines: "1-54"
    role: "primary"
  - path: "ts/generated/wire/relu.ts"
    lines: "1-58"
    role: "primary"
  - path: "ts/generated/wire/store.ts"
    lines: "1-61"
    role: "primary"
  - path: "ts/generated/wire/trace.ts"
    lines: "1-91"
    role: "primary"
  - path: "ts/generated/wire.ts"
    lines: "1-13"
    role: "primary"
  - path: "ts/http-bench-config.test.ts"
    lines: "1-31"
    role: "test"
  - path: "ts/http-bench-config.ts"
    lines: "1-30"
    role: "primary"
  - path: "ts/http-bench.ts"
    lines: "1-55"
    role: "primary"
  - path: "ts/http-client.test.ts"
    lines: "1-18"
    role: "test"
  - path: "ts/http-client.ts"
    lines: "1-12"
    role: "primary"
  - path: "ts/http-metrics.test.ts"
    lines: "1-8"
    role: "test"
  - path: "ts/http-metrics.ts"
    lines: "1-15"
    role: "primary"
  - path: "ts/smoke.ts"
    lines: "1-1"
    role: "primary"
  - path: "ts/stream-inspect.ts"
    lines: "1-8"
    role: "primary"
  - path: "ts/stream.test.ts"
    lines: "1-28"
    role: "test"
  - path: "ts/stream.ts"
    lines: "1-47"
    role: "primary"
  - path: "ts/trace.test.ts"
    lines: "1-45"
    role: "test"
  - path: "ts/trace.ts"
    lines: "1-73"
    role: "primary"
  - path: "tsconfig.json"
    lines: "1-1"
    role: "config"
related_issues: []
related_documents: ["docs/DESIGN.md", "docs/SOURCE_SPEC.md", "docs/ADVERSARIAL_REVIEW.md", "docs/NEXT_STEPS.md", "docs/FILE_MAP.md"]
tags: [rust, tokio, metal, typescript-7.1, tsrs, flatbuffers]
---
# Rust Server

Nemotron 3.5 Lightning native migration is **design-only** pending the preregistered loader, parity, serving, and cutover gates in [docs/NEMOTRON_H_MIGRATION_DESIGN.md](docs/NEMOTRON_H_MIGRATION_DESIGN.md). The present native executor remains Qwen Combined-specific; do not point ARES's Nemo endpoint at this Rust HTTP server yet.

## Executive Summary

A TypeScript trace reaches pure integer Metal kernels through Rust, shared buffers and Tokio receipts. The default build now also has an in-process Rust-owned MLX tensor executor with a compiled C++ bridge, typed graphs and completion-owned resource admission; it uses no Python worker or JSON transport. The earlier external model adapter is disabled by default. Full native Qwen generation, tensor batching and AMX/ANE remain unqualified; see [native backend design and framework synthesis](docs/NATIVE_MLX_BACKEND.md).

Spec 15 now owns opt-in proposer admission and deterministic arbitration: bounded qualification/probes, measured cost per committed token, and audit-epoch trust decay. Native draft leases survive waiter cancellation through backend completion. Retrieval is the supplied plugin; no trained MTP is active. See [design, configuration and evidence](docs/SPEC15_DRAFT_ADMISSION.md). Cache declared-context coverage and speculative committed tokens per target call are separate audit figures.

## Problem Statement

The original float prototype could not satisfy the requested deterministic fixed-point execution. The numerical contract and its judges needed to change together.

## Solution Overview

`TypeScript 7.1 → FlatBuffers version 3 → verified borrowed views → Rust SSA → integer MSL → shared Metal buffers → Tokio receipt`.

The currently tested integer baseline is **signed Q1.31 i32**: raw values represent value/2147483648. Each operand is cast to `int64_t` before multiplication; each product is floor-shifted by 31, then summed in 64 bits. Bias, ReLU and final saturation to INT32_MAX follow. Every output must match exactly. The user confirmed 32-bit storage and 31 fractional bits. CORDIC sin, cos, atan2 and tanh are implemented through the same pipeline.

Each GEMM output uses one 32-thread SIMD-group. Lanes accumulate strided K terms, then reduce signed 64-bit partials through five shuffle-down stages, shuffling both uint32 halves and reconstructing the full word. No threadgroup scratch or barriers occur in this reduction. One SIMD-group is dispatched per threadgroup/output; cross-group reduction is not needed. Runtime checks the pipeline execution width is 32. This establishes correctness, not a measured speedup over other grid choices.

The six supported graph families are fixed-point GEMM+bias+ReLU, add+bias+ReLU, CORDIC sin, cos, atan2 and tanh. Subtraction is not a standalone graph operation; CORDIC uses integer add/sub internally. Unsupported graphs fail closed. See [contract](docs/FIXED_POINT.md).

### CORDIC units and limits

Sin/cos inputs and atan2 outputs are normalized radians/π. Raw 0 means zero angle; 1073741824 means π/2; INT32_MIN means -π. Positive π wraps to -π; atan2(0,0)=0. Atan2 inputs are Y then X. Tanh accepts dimensionless Q1.31 inputs in [-1,1); wider activation ranges need a separate scale contract. Raw outputs are Q1.31. Positive unity saturates to INT32_MAX.

CORDIC uses 48 circular iterations and hyperbolic iterations 1–47 with repeated steps 4,13,40, Q60 int64 internal state and restoring integer division for tanh. Constants are committed and regenerated with 90-digit Decimal arithmetic. CPU/GPU results must match bit for bit; analytic accuracy has a separate 2.01-raw-unit gate. This is deterministic approximation, not exact transcendental arithmetic.

## Build and use

Run from `/Users/stewartbarteau/Desktop/GitHub/Rust-TS-Tokio-Inference-Engine`:

```sh
# package.json, ts/trace.ts and src/main.rs — build and execute raw integer inputs.
npm ci
npx tsrs -p tsconfig.json
npx tsc --version
cargo build --release --locked
npx tsx ts/trace.ts
./run.sh kernel-judge artifacts
./run.sh run artifacts/trace.amvk artifacts/inputs.json
./run.sh capabilities
# ts/trace.ts — choose sin, cos, atan2 or tanh; dimensions M x N.
npx tsx ts/trace.ts artifacts/tanh 73 1 91 tanh
./run.sh kernel-judge artifacts/tanh
./run.sh run artifacts/tanh/trace.amvk artifacts/tanh/inputs.json
```

`run TRACE INPUTS.json` accepts a JSON object mapping input names to flat **raw i32 integer arrays**. Float values and integers outside i32 range are rejected. Trace versions 1 and 2 are rejected so old float traces cannot silently acquire integer semantics. The schema's legacy default remains 1 deliberately; the current producer explicitly writes 3.

TypeScript is pinned to **7.1.0-beta**, tsrs to **0.18.0-ts7.1.0-dev.20260929**. Both compiler gates are required. Flatc is 25.12.19; Rust and Node dependencies have lockfiles. Current judges use Python's standard library, not MLX. `requirements-bench.txt` records the historical float comparison dependency only.

```sh
# src/gpu.rs — native capture, destination must be absent.
METAL_CAPTURE_ENABLED=1 ./run.sh kernel-judge artifacts "$PWD/artifacts/manual.gputrace"
```

## Implementation Details

Exact file line references are in [FILE_MAP.md](docs/FILE_MAP.md). The full source document was read and preserved in SOURCE_SPEC.md. User destination, toolchain and numerical requirements take precedence over that reference document.

| Language | Component | Reason |
| --- | --- | --- |
| TypeScript 7.1 | Trace builder | Typed graph recording |
| Rust | Validation, memory, backend and Tokio | Ownership and bounded admission |
| MSL | Integer kernels | Native GPU arithmetic and SIMD shuffles |
| C++ | Signpost bridge | Native Apple telemetry |
| Python | Independent integer oracle and judges | Arbitrary-precision arithmetic outside runtime |

This implementation was not directly grounded in published literature. It applies a defined fixed-point contract and established serialization, ownership and reduction patterns. Apple references: [64-bit signed type](https://developer.apple.com/documentation/metal/mtldatatype/long), [SIMD instructions](https://developer.apple.com/videos/play/tech-talks/10876/). Compilation and exact parity on the local M5 Pro gate hardware behavior.

### Resource ownership and bounds

Metal allocates `StorageModeShared` buffers directly. Page-rounded admission budgets are checked against actual `allocatedSize`. Exact-size buffers are pooled after command completion; there is no ring buffer or suballocation. Each persistent worker lane retains its own device/queue, bounded pipeline LRU and pool. Inputs are overwritten and outputs poisoned before use. Driver allocations are reported separately from the buffer cap.

Trace limit 64 KiB, dimensions 1–4096, M×K×N <=536870912, at most 32 external arrays totaling 4 MiB at runtime admission (single kernels use up to three). Queue capacity 1–32 plus three active worker lanes by default, optionally two. The existing 64 MiB resident and 16 MiB idle buffer budgets are divided across lanes; pipeline caches retain up to 8 entries per lane. CLI JSON limit 32 MiB; dispatch repeat limit 1000. Runtime lanes await completion callbacks asynchronously; CPU preparation and output reading run in at most one blocking task per lane. Full reference validation is test/feature gated; production checks every 1000th successful receipt in a bounded background Tokio worker. No application path calls Metal waitUntilCompleted. Synchronous judges wait on a bounded Rust callback channel.

The independent matrix reference uses i128 products, Euclidean division and accumulation. CORDIC uses a deterministic integer CPU reference plus independent analytic accuracy judges. The kernel's i64 bound is safe for full-range i32 and K<=4096. Validation remains enabled in caller wall times. Receipt construction copies results into Rust storage.

## Bounded asynchronous completion

`Runtime::new(capacity)` defaults to **3** in-flight slots. `Runtime::with_in_flight(capacity, limit)` accepts **2 or 3**. CLI runtime commands read `RUST_SERVER_IN_FLIGHT`; unsupported values fail before GPU work:

```sh
# src/main.rs — select three slots for the existing typed runtime.
RUST_SERVER_IN_FLIGHT=3 ./run.sh run artifacts/tanh/trace.amvk artifacts/tanh/inputs.json
```

A shared Tokio semaphore gates preparation/encoding across all worker lanes. The copied Metal completion block owns the permit and retained buffer handles until native completion. It then releases those resources and wakes a Tokio oneshot. Cancellation of a receipt receiver does not release or recycle committed buffers. Dropping Runtime closes admission and drains accepted jobs. A lane returns to its pool only after completion and result validation.

Receipts include `worker_id` and shared `flight` counters. Pool/cache counters are lane-local; device allocation reports cover the process's Metal device resources. Splitting the total buffer budget can reduce the maximum admitted single-job size; compiled pipelines may be duplicated across lanes. Driver/pipeline allocations remain outside the buffer cap. See [design, ownership and evidence](docs/ASYNC_COMPLETION.md).

## Testing Evidence

| File | Coverage |
| --- | --- |
| tests/async_completion.rs, src/completion.rs, src/gpu.rs | Semaphore caps, native callback ownership, canceled waiters, errors, queue drain, two/three-lane pressure |
| tests/cordic.rs | Circular/hyperbolic accuracy, axes/quadrants/tiny vectors, repeats, graph mutations, dynamic shapes and runtime recovery |
| tests/fixed_point.rs | Explicit widening, floor shifts, saturation, full-range cancellation, K up to 4096, SIMD boundaries, randomized exact parity and repeatability |
| tests/adversarial.rs | 10,000 malformed traces, graph/layout mutations, input rejection, tails, pressure, cancellation and producer concurrency |
| tests/resources.rs, src/backend.rs | Cache/pool ownership, eviction, budgets, recovery and mixed-family routing |
| ts/trace.test.ts | Five trace and handle validation tests, including version 3 |
| judges/benchmark.py | Independent arbitrary-precision Python comparison of every saved output |
| tests/serving.rs, tests/rapid_rpc.rs | Typed KV, integer codec, bounded iterations, panic/cancellation/error/pressure and hostile subprocess protocol |
| judges/model_ab.py | Separately recorded real Qwen regular/TurboQuant A/B and resumed-decode logit comparisons |
| judges/run.py | Codegen, Rust/TS gates, CLI, receipts, native signposts, GPU capture and source manifest |

The final ordered run passed **83 Rust tests in each normal/debug-validation posture, 5 TypeScript tests**, Clippy, formatting, both TypeScript 7.1 compiler gates, exact Python parity, 24 native signpost pairs, CLI rejection checks and GPU capture. At each in-flight setting, the 24-job runtime judge completed all 24 callbacks with zero leaked permits; observed peak outstanding command buffers were exactly 2 and 3. Run `python3 judges/run.py` for the complete suite. Current evidence is in `evidence/`; `judge-summary.json` and `source-sha256.json` bind it to source. Historical float evidence is preserved in `evidence-float-v1/` and does not qualify integer performance. The separate model diagnostic compares regular and TurboQuant prefix storage under MLX; no full integer-versus-MLX model comparison, sustained thermal qualification or integer speedup is claimed.

The independent analytic judge checked **6,643 outputs per CORDIC function**. Maximum observed error was below one raw Q1.31 unit in that saved workload; the separate edge/random Rust/Metal test reached one raw unit. All GPU values matched the deterministic integer reference exactly. These sampled results are not an exhaustive proof over every input pair.

## Was It Proven Necessary?

Integer storage and arithmetic are necessary for the user's requested contract. This does not establish model-quality equivalence or prove a throughput advantage over floating-point hardware.

## Deployment / Rollout

Local prototype only; no merge, deployment or existing service replacement. Documents remain draft with single-author review. Rollback must restore the numerical implementation and matching wire producer together. Per-job receipts and native signposts expose failures and timings. Native process crashes and GPU hangs still need stronger isolation.

## Next Stage of Implementation

Qualify the real model path on held-out quality/SLO workloads, implement tensor-batched hybrid state handling, then completion-safe prefix reuse, packed attention and serving transports. [Model integration](docs/MODEL_INTEGRATION.md) records the actual boundary; [accelerator roadmap](docs/ACCELERATOR_ROADMAP.md) covers AMX and ANE.

## What We Learned

The location of each fixed-point shift is part of the contract. Reordering exact additions is safe only while the accumulator bound holds. Shuffling both halves preserves signed 64-bit partials without shared scratch. Local measurements are required before claiming speed.

Known dependency limitation: `block 0.1.6` is flagged future-incompatible by Cargo; current compiler checks pass.

## Changelog

Unreleased (branch `codex/throughput-dspark-turboquant`) — 2026-11-02 — `native_http.rs`: clamp `max_in_flight` to the Config-gated 2..3 envelope (`max_connections.min(3).max(2)`); the unclamped `min(16).max(1)` rejected every bench launch (`max_connections=8`). Live 8010 probe (mtp/width4/group40/fused-recurrent/eager): 34.27 and 43.36 E2E tok/s warm, decode 49–56 tok/s, TTFT 0.36–1.4 s. Frozen-refs cleared 2026-11-02: 4 Oct-25 files removed to Trash (rapid sidecar + name map + audit + design.md), identity restored to refs 509cc9…. Re-probe http-bench mtp/width4/group40/fused/eager, 1000 tokens/cell, closed (evidence/native-mtp-reprobe-20261102/, untracked): lanes1 35.58, lanes3 36.30 E2E tok/s, single-lane decode 49.99 tok/s, TTFT mean 0.53s single / 1.17s 3-lane, acceptance 1320/1368 = 96.49%, exact-reference PASS, drain clean. Single-lane reproduced brigade 34.27; lanes3 below brigade 43.36, in line with repo width4 lanes3 history (34-37). 90 tok/s not yet met. Width-8 treatment (same flags, `--draft-width 8`, 3×128-token probes): E2E 30.13/51.16/32.42 tok/s, decode 35–70 tok/s, acceptance 269/302 = 89.07% — below the 90% gate, NOT promoted. Baseline width-4 stands.

1.10.0 — 2026-10-22 — Persistent native weights, mixed affine quantization, attention/recurrent/MoE tensor operators and transactional recurrent batching; full model generation remains unqualified.

1.8.0 — 2026-10-22 — Real Qwen/Rapid integration, bounded token scheduling, typed KV, regular/TurboQuant diagnostic A/B, 83-test Rust gates and explicit production limits.

| Version | Date | Author | Change |
| --- | --- | --- | --- |
| 1.4.0 | 2026-10-22 | Codex | Semaphore-capped 2/3 command buffers, native callback-to-Tokio completion and owned worker lanes |
| 1.3.0 | 2026-10-21 | Codex | Integer baseline, explicit int64 operands and SIMD shuffle reduction; Q1.31 confirmed; circular/hyperbolic CORDIC wired and qualified |
| 1.1.0 | 2026-10-21 | Codex | Persistent resources and second kernel family |
| 1.0.0 | 2026-10-21 | Codex | Original float compiler-to-GPU proof |

## Threadgroup macro throughput experiment

[Design and measurement contract](docs/GRID_THROUGHPUT.md): explicit 64/128/256/512-thread groups at command-buffer caps 2/3, independent 1000/1500/2000-request Rust boundary windows, three repetitions. GEMM assigns each SIMD-group its own output column with guarded tails. Defaults remain unchanged. The original full-validation measurements are archived in `evidence-macro-validated-v1/`; the historical BENCH-MODE rerun uses deterministic background one-in-1000 sampling, described below. Run `cargo build --release --locked` then `python3 judges/macro.py`; historical benchmark measurements are archived in `evidence/macro-throughput.json`. These measurements describe the 128-cube kernel runtime, not model token throughput.

Measured 72 windows / 108,000 validated requests: [median rates and limits](docs/GRID_THROUGHPUT.md#observed-results). All requested widths passed; CPU reference validation dominated that historical boundary. Detailed latency and native completion counters are archived with each window.

Final verification for this experiment: **45 Rust tests and 5 TypeScript tests passed**, plus the complete ordered compiler, numerical, native completion, signpost, and Metal capture gates.

## Production receipts and GPU chains

Default in-flight cap is **3**. Full synchronous CPU Q1.31 validation is compiled into backend execution only under `cfg(test)` or `--features debug-validation`. Production receipts explicitly report `validation_performed: false`, `max_abs_error: null`, and `validation_ms: 0`.

Every 1000th successful runtime receipt is checked asynchronously by a bounded Tokio background worker. `Runtime::validation_stats()` exposes scheduled/passed/failed counts and the last error; call `flush_validation().await` after awaiting all receipts and before shutting down Tokio. A mismatch latches admission unhealthy. No sampled check is silently dropped. Returned receipts precede background-check completion.

`Runtime::submit_chain(ChainJob { traces, inputs })` accepts 1–16 stage traces. Each later stage's first input consumes the preceding output with exact shape matching; remaining inputs bind by external name. Stages encode in **one Metal command buffer and one compute encoder**, declaring read/write resource usage and explicit activation memory barriers. Existing GEMM+bias+ReLU remains fused. Intermediates stay in shared GPU buffers until completion.

CLI example after the standard judge generates fixture artifacts:

```sh
./run.sh run-chain artifacts/rectangular/inputs.json artifacts/rectangular/trace.amvk artifacts/sin/trace.amvk artifacts/cos/trace.amvk artifacts/tanh/trace.amvk
cargo test --locked --features debug-validation
```

[Design, limits, and verification](docs/PRODUCTION_PIPELINE.md). Previous full-validation macro evidence is retained in `evidence-macro-validated-v1/`; production macro rows explicitly record the sampling policy and drained sample counters. Sampling uses additional bounded host snapshots (3 queued, one active, up to one pending per lane); these are separate from the 64 MiB GPU allocation budget.

Historical kernel-chain-stage verification: **54 Rust tests passed in both production and debug-validation builds; 5 TypeScript tests passed**. Production macro rerun: 72 windows / 108,000 timed requests, 96 background checks passed. [Production results and limits](docs/PRODUCTION_PIPELINE.md#production-macro-results).

## Spec 15 cache controller

[Design and limits](docs/SPEC15_IMPLEMENTATION.md) implements exact 16-token prefix blocks joined to plan branches: SHA-256 identity isolation, immutable tail forks, reference/step/anchor holds, boundary-only leaf reclamation, epoch Q1.31 round-to-nearest-even decay, anchor budgets, continuation-first bounded admission, queue expiry, and separate unknown-output reservations.

Every cache constant is explicit configuration; `fixtures/cache-config-bench.json` is an **experimental test profile**, not production tuning. Payloads are opaque bytes supplied by `Controller::fulfill` through a prefill callback. These opaque controller blocks are not yet connected to the actual Qwen producer/consumer; the new Qwen backend owns its separate real model state. `Runtime::submit_cached` retains a cache step lease through native GPU completion; existing kernels do not consume these cache payloads as model KV.

```sh
./run.sh cache-judge fixtures/cache-config-bench.json
cargo test --locked --test cache_control
```

The CLI judge labels its payloads SYNTHETIC-NONMODEL. Cache telemetry reports production_qualified=false. Ready prefill tickets reserve bytes before computing; duplicate shared-prefix work queues behind its producer, and resident context never calls the producer again. Close branches, finish native steps, then commit boundaries; use one audit call per successive epoch. Unknown estimates remain separate from exact coverage and explicit capacity reservations.

**Sampling ruling:** proposed random-policy rates/thresholds remain inactive. `Runtime::with_sampling` accepts explicit deterministic bench configuration; `DynamicDraft` is refused. Receipts/counters label DETERMINISTIC-MODE and production_sampling_claims=false. Earlier fixed-cadence throughput results are BENCH-MODE observations, not approved production sampling claims. See [policy status](docs/SAMPLING_POLICY_STATUS.md).

Historical Spec 15-stage verification: **67 Rust tests passed in each normal/debug-validation build, plus 5 TypeScript tests and the complete ordered compiler/numerical/native gates**. Scope remains a tested cache control plane with opaque payloads, not a model-serving qualification.

## Proposed serving architecture and next delivery

[Serving architecture](docs/SERVING_ARCHITECTURE.md) specifies proposed tuning commands, an iteration scheduler, regular/TurboQuant KV interfaces, pressure and quality gates, and the ordered route to Apple-native model serving. The broader commands remain proposed; `model-run` and `config check|print` now implement a documented subset. The experimental model path below supersedes the earlier first-model milestone. Sampling draft values remain inactive.

## Historical external Qwen model integration — legacy feature only

The retained OptiQ A/B used the bounded Rust iteration scheduler and a private Rapid/MLX worker. This path now requires the explicit `legacy-python` feature and is excluded from default builds; commands below are historical interface examples. Current reproduction profiles target Stewart's selected fused Opus/Cyber checkpoint, so rerunning them would be a new experiment. These historical results do not qualify that fused checkpoint. Custom Metal kernels remain integer-only.

```sh
# src/main.rs — explicit local profile and bounded prompts; regular KV remains default.
./run.sh config check --config fixtures/qwen-serving.json
./run.sh model-run fixtures/qwen-serving.json fixtures/qwen-prompts.json 16
./run.sh model-run fixtures/qwen-serving.json fixtures/qwen-prompts.json 16 --kv-codec rapid-turboquant-k8v4
```

See [implementation, tuning flags and evidence](docs/MODEL_INTEGRATION.md) and [adversarial review](docs/MODEL_ADVERSARIAL_REVIEW.md). TurboQuant is prefix-storage compression with materialization before attention; the backend does not yet tensor-batch sequences. MLX native command-buffer counts are not capped by this adapter. Rust state/workspace reservations and measured MLX physical allocations are reported separately. Production sampling proposals remain inactive.

Next: broader quality/SLO qualification, tensor-batched hybrid decode, completion-safe recurrent/prefix reuse, packed attention and serving transports. Earlier roadmap sections describe stage history; they do not supersede this implementation's explicit limits.

The retained A/B loaded the OptiQ checkpoint without a Fable adapter. It does not qualify the selected fused checkpoint; see [checkpoint correction and next-round gates](docs/MODEL_INTEGRATION.md#checkpoint-correction--fabelcyber-qualification-pending). Stewart subsequently identified the intended workhorse as `/Users/stewartbarteau/models/fused/Qwen3.6-MoE-Combined`.

## Native Rust MLX backend — current delivery

`Rust typed graph → bounded admission → native executor thread → C ABI → MLX C++ → Metal → CPU-owned typed receipt`. Default admission is three graphs. A joint completion ledger reserves host staging bytes, logical tensor bytes and graph nodes atomically; cancellation does not return those reservations before native completion. The backend supports dense F32 multiplication, affine Q4 multiplication, RMS normalization and raw I32/U32 elementwise buffers. This tensor interface remains separate from the complete hybrid generation executor described below.

```sh
# build.rs — native headers and libraries must be present; no Python build discovery.
MLX_ROOT=/absolute/path/to/native/mlx/sdk cargo build --release --locked
# src/main.rs — built-in typed tensor checks and macro throughput; no JSON arguments.
./target/release/rust-server native-mlx
./target/release/rust-server native-mlx bench
```

The locally staged SDK is `vendor/mlx` (ignored); `MLX_ROOT` overrides it. It contains native headers, `libmlx.dylib`, `libjaccl.dylib` and `mlx.metallib`. No Python extension is linked. The original SDK was copied from the installed MLX 0.32.4 distribution; this is reuse of the native SDK, not a rewrite of MLX's C++/Metal implementation in Rust.

Current model scope is limited to two targets: **Qwen3.6 Combined MoE is the workhorse**, at `/Users/stewartbarteau/models/fused/Qwen3.6-MoE-Combined`; **abliterated Qwen3.8 27B is the only other integration target**. Workhorse model smoke tests use the fused checkpoint recorded in `fixtures/native-model.path`; Qwen3.8 qualification must identify its exact abliteration artifact separately. No additional model integrations are in scope. Current tensor tests and matrix benchmarks are synthetic and make no model-generation claims. [Design, comparison, limitations and next steps](docs/NATIVE_MLX_BACKEND.md).

1.9.0 — 2026-10-22 — Native Rust-owned MLX tensor executor and joint completion ledger; default Python adapter disabled; framework synthesis, 89-test Rust gates and selected fused checkpoint recorded. Qwen forward remains next-stage work.


## Persistent native weights and operator execution

The next native increment retains one immutable checkpoint store per executor across tensor graphs. Rust fingerprints checkpoint artifacts, rejects malformed metadata and cross-owner parameters, and uses exact per-module affine quantization (2/3/4/5/6/8 bits; groups 32/64/128). The selected Combined MoE checkpoint is the workhorse; no model substitution is permitted. Local standard checkpoint metadata is parsed in Rust; runtime tensors cross an in-process C ABI with no Python worker or JSON transport.

```sh
# src/main.rs — selected checkpoint fingerprint and persistent projection smoke only.
cargo run --release --locked -- native-mlx weights
```

Native operators cover RoPE, causal GQA attention, FP32 gated-delta recurrence, top-k routing, gathered quantized experts and weighted reduction. RecurrentBank provides bounded per-sequence CPU snapshots, exclusive row reservations, completion-only atomic commits and cancellation rollback. These operator/tensor building blocks now support the separate full-model executor below. Strict generation qualification remains failed. MTP presence is reported separately from execution. Logical parameter payload accounting is not a physical GPU residency measurement.

See [design and qualification gates](docs/NATIVE_WEIGHTS_EXECUTION.md). Existing custom Metal kernels remain integer-only Q1.31. Proposed production sampling rates remain inactive.

## Git checkpoint

The canonical project lives at `/Users/stewartbarteau/Desktop/GitHub/Rust-TS-Tokio-Inference-Engine` in the existing [GitHub repository](https://github.com/sbarteau2022/Rust-TS-Tokio-Inference-Engine). The former Desktop `RUST SERVER` path is a compatibility symlink to this checkout. The initial standalone commit is retained locally on `codex/standalone-checkpoint`; delivery continues on the existing repository history. Source, documentation, fixtures and retained verification evidence are tracked. Build outputs, installed dependencies, the local MLX SDK, GPU captures and interpreter caches are excluded. Model weights remain outside this repository. A Git checkpoint does not promote full-model generation or production readiness; the qualification limits above still apply. The existing `origin` remote is retained; model weights and the local MLX SDK are not uploaded.

## Complete native hybrid generation — qualification blocked

Combined now executes all 40 hybrid layers, including convolution/GDN recurrence, full attention with regular KV, sparse/shared MoE, embeddings and output head. Rust tokenization binds the checkpoint template hash; single-turn text with thinking disabled is supported. The bounded scheduler owns unified immutable KV/convolution/recurrent snapshots and drains its native worker on shutdown. There is no Python worker or JSON runtime transport.

```sh
# src/main.rs — selected Combined checkpoint only; native reference defaults to FP32.
cargo run --release --locked -- native-generate "Reply with exactly: READY" 8 --activation f32 --device gpu
# Fixed qualification suite; a failed gate intentionally exits nonzero.
cargo run --release --locked -- native-qualify
```

FP32 passes the preregistered chunk-versus-token continuation bound; BF16 failed it and its evidence is retained. The fixed held-out suite scores **15/16**, with one strict formatting failure (`No.` versus `no`); CPU reproduces that response. Expectations were not relaxed. **Full-model qualification remains blocked.** See [design, evidence and remaining gates](docs/NATIVE_QWEN_GENERATION.md).

Limits: context 512, chunks eight, three resident sequences/admitted native operations; serial row execution, CPU-owned state snapshots, regular KV only. MLX internal command-buffer counts and physical workspace are not hard-capped by Rust's logical reservations. No TurboQuant attention, MTP, vision, ANE, AMX acceleration or production throughput claim is established. Existing custom Metal kernels remain integer-only; this model reference explicitly uses floating activations.

1.11.0 — 2026-10-22 — Complete native Combined hybrid decoder, native tokenizer, unified state and scheduler integration; retain failed strict held-out qualification.

Custom drafting-head candidate: evaluate a checkpoint-bound hidden-state head with exact target verification and atomic KV/convolution/recurrent rollback; native MTP remains disabled. The design and unresolved intermediate-state requirement are in [the generation design](docs/NATIVE_QWEN_GENERATION.md). No custom head is implemented or qualified yet.

## Exact output choices — explicit decoding contract

Use `native-generate "QUESTION" 8 --choices yes,no` to require a canonical choice and EOS. Both answers remain available; target logits choose among legal next tokens. Choices are bounded, checked before admission, isolated per request and fingerprinted in receipts. Unsupported backends reject them. This controls generation itself; it does not lowercase or strip punctuation after generation.

`native-qualify` retains the original unconstrained 16-case gate. `native-qualify --contracts` is a separate profile: the unchanged borrowing case declares both yes/no choices, and four additional balanced yes/no cases check both semantic answers. The original failure is retained; constrained compliance is not evidence of improved unrestricted instruction following. See [design and results](docs/NATIVE_QWEN_GENERATION.md).

## Typed native model IR; tokenization at I/O

The native boundary module owns chat rendering, Rust tokenization, detokenization and CLI qualification. Core model execution receives validated prefill/decode IR and unified state; no inner text/tokenizer round trips occur. Rust compiles an immutable indexed hybrid layer program which the C ABI validates and executes. Combined's trained token IDs and numerical equations are preserved. This is typed execution/control IR, not an MLIR dialect, a byte-based replacement vocabulary or a demonstrated symplectic model.

The pre-IR constrained model smoke passed 20/20 while the raw profile remained 15/16. Those findings and their source/binary bindings are retained under evidence/native-choices. Post-IR regression and model results are recorded separately under evidence/native-ir. See [boundary design, invariants and findings](docs/NATIVE_QWEN_GENERATION.md).

1.13.0 — 2026-10-22 — Explicit per-request output choices; separate raw/constrained qualification; typed native model-step/layer IR and lexical I/O boundary.

Post-IR result: **20/20 constrained smoke**, with continuation and drain passing; reported outputs/metrics match the pre-IR run. Regression passed 113 default / 113 debug / 87 minimal-feature Rust tests, five TS tests and the existing compiler/Metal gates. The original unconstrained profile remains 15/16; broader model quality remains unqualified. [Recorded findings](evidence/native-ir/summary.json).

## Extended qualification gate

`cargo run --release --locked -- native-qualify --extended` runs 24 new authored Rust/security cases plus actual Combined context-512 continuation, overflow rejection and three-fork serial/concurrent isolation. Declared choices and unconstrained cases are reported separately. This is a local engineering gate; independent full-model reference logits and production/domain qualification remain missing. The original 16/20-case suites are preserved. See [preregistered design and measured outcome](docs/NATIVE_QWEN_GENERATION.md).

Historical extended result before the attention correction: **23/24; local model gate FAILED**. Context-512 chunk-versus-token continuation exceeds the fixed drift bounds (logits 0.05924, state 0.01250; limit 0.01). Overflow rejection, three-fork isolation and drain pass. Regression passes 114 default / 114 debug / 87 minimal Rust tests and TS/Metal/compiler gates. [Failure evidence](evidence/native-extended/summary.json). Next: identify the first divergent operator and establish independent reference evidence before device-state/batching optimization.


## Attention divergence diagnosis and correction

`cargo run --release --locked -- native-diagnose` opt-in traces five stages per
layer from the same context-504 snapshot, checks trace/untraced equivalence, and
compares attention with an independent scalar FP64 oracle on actual Q/K/V.
Normal execution allocates no trace and runs no CPU attention validation.

The first divergence was layer 3 attention. Both fused SDPA and explicit batched
FP32 matrix operations differed from the scalar oracle; single-query SDPA also
failed at short context. The accepted reference uses FP32 elementwise products,
stable softmax and reductions with explicit cached causal visibility. This
establishes observed dispatch-dependent numerical error, not its unverified
hardware-internal cause. Custom integer Metal kernels remain unchanged.

Context-512 logit NRMSE improves from **0.05924135 to 0.000000379**; state NRMSE
from **0.01249746 to 0.000000336**. Trace controls are unchanged, all traced
attention calls pass the 1e-5 scalar-oracle bound, and no layer-stage drift exceeds
1e-4. This is a correctness reference path with no throughput promotion.
Full-model independent reference and semantic qualification remain separate gates.
See [diagnosis and final qualification evidence](evidence/native-diagnose/EXPERIMENTS.md).

1.15.0 — 2026-10-22 — Bounded opt-in layer tracing, independent FP64 attention
oracle, adversarial trace validation and corrected FP32 attention reference.

Final unchanged-fixture results after correction: **20/20 constrained smoke**,
**23/24 extended domain cases**, **15/16 raw smoke**. Context continuation,
overflow rejection, three-fork isolation and drain pass. The cancellation-domain
answer remains wrong (`no` versus `yes`); the raw formatting failure remains.
Full-model qualification stays blocked. Regression: 114 default / 114 debug /
87 minimal Rust tests, five TS tests, Clippy, compiler/Metal gates and sanitizer
harnesses pass. Next: independently validate exact-checkpoint projections and
full-model logits, then resolve semantic qualification before optimizing attention,
device-resident state, batching or a drafting head.


## Independent sampled projection reference

`cargo run --release --locked -- native-reference` checks the unchanged r10
cancellation case with an independent scalar FP64 affine-dequantization/dot
product oracle. `--device cpu` repeats the diagnostic as a backend control.
The command exits nonzero while that semantic gate fails; it does not repair an
answer or replace the normal constrained-generation scheduler.

Each backend passes **871 projection probes** over ordinary projection rows,
sampled routed expert outputs at the first/last tail tokens, and both exact
`yes`/`no` LM-head channels. Maximum sampled NRMSE: GPU **7.75e-7**, CPU
**6.89e-7**, against a fixed 1e-4 limit. Checked and unchecked execution match.
Observed checkpoint projections here are 4/8-bit, group 64; a separate 55-case
sanitized harness covers 2/3/4/5/6/8-bit packing and groups 32/64/128.

The failure remains: GPU favors `no` by **0.108324** logits; CPU by **0.133287**.
The two final-head scalar checks have maximum absolute errors below 1.71e-6,
well below those margins. This rules out the sampled projection arithmetic as
the immediate cause, given the supplied hidden states. It does not establish
correctness of unsampled channels, checkpoint parsing, recurrent equations or
the complete model. Full-model qualification remains blocked. Production calls
perform no projection probes; custom integer Metal kernels are unchanged.

Next: independent checkpoint-byte ingestion and scalar recurrent/normalization/
RoPE checks to establish full-logit fidelity before attributing the remaining
failure to model quality or optimizing state, batching and drafting.
See [design and findings](docs/NATIVE_QWEN_GENERATION.md).

1.16.0 — 2026-10-22 — Opt-in sampled FP64 projection oracle, focused output-head
checks, CPU/GPU semantic diagnostics and adversarial interface qualification.

Verification for 1.16.0: **114 default / 114 debug / 87 minimal Rust tests**, five
TS tests, 55 sanitized scalar cases, 12,000 malformed FFI cases, Clippy and the
existing Metal/compiler gates pass. Context-512 parity remains unchanged. The
rerun extended gate remains **23/24**, with continuation, overflow, isolation and
drain passing. [Recorded results](evidence/native-reference/summary.json).


## Independent ingestion and complete operator diagnostics

`native-ingestion` compares every native-loaded tensor byte, shape and dtype
against checkpoint shard payloads. Combined passes **1,757 tensors / 19,508,787,456
bytes**. `native-reference --full` checks all projection channels (including every
active expert and the complete vocabulary head) and all prefill chunks of frozen
r10. Scalar FP64 checks cover embeddings, RMS, RoPE, convolution, recurrence,
attention, router/top-k, activations, gating, mixtures and residual additions.
These checks observe native operands; they are **not an independent model graph**.
They run only in explicit diagnostics, never on the serving hot path.

The expanded check exposed a real embedding defect: BF16 affine scales/biases
were rounded before the requested FP32 result. The FP32 profile now widens
scales/biases before dequantization. The failed real-model gate and a BF16 fixture
negative control are retained. Removing the correction makes that regression
fail. BF16 execution remains unqualified.

Corrected full-prompt diagnostic: **133,880 projection tiles** (maximum NRMSE
2.30e-6; limit 1e-4), **2,768 operator checks** (2.63e-7; limit 1e-5), and **40
attention checks** (2.88e-7; limit 1e-5) pass. Checked/unchecked execution matches;
chunk/single control error is 6.07e-7. The unchanged cancellation case still
chooses `no` over `yes` by **0.107872** logits. Numerical correction does not
establish semantic qualification. See [retained evidence](evidence/native-operators/EXPERIMENTS.md).

1.17.0 — 2026-10-22 — Full ingestion audit, complete composed FP64 operator
checks, bounded all-channel diagnostics and BF16 embedding arithmetic correction.


Final-source regression for 1.17.0: **116 default / 116 debug / 87 minimal Rust
tests**, five TS tests, 93 scalar projection/embedding cases, 43 scalar operator
cases, 14,000 malformed FFI descriptors, Clippy and Metal/compiler gates pass.
Combined emits `READY` then EOS. Unchanged model gates remain **20/20 contracted,
15/16 raw, 23/24 extended**; context-512 continuation, overflow, isolation and
drain pass. These are limited local results, not production qualification.


## Frozen-failure discriminators

The native baseline already has speculation and prefix reuse disabled and regular
FP32 KV. These are recorded as existing settings, not counted as ablations;
KV-only 16-bit native control is unsupported. The separately authorized stock
mlx-lm reference remains outside the Rust server. Its checkpoint-dtype lane has
unquantized BF16 KV; its widened-parameter lane has FP32 KV.

A stock-loader hazard was observed: glob-loading the separate MTP sidecar shifts
already-sanitized main norms and produces garbled text. The accepted reference
uses unchanged stock engine code on a symlink view of exactly the four indexed
main shards and the same boundary artifacts. The failed original-directory run
is retained. All 166 installed mlx-lm Python source files match package RECORD;
no Rapid/DSpark/DFlash modules are imported. Both prompts' template and token IDs
match the native boundary exactly.

Stock reproduces cancellation `No` and borrowing `No.` in both profiles. The
lowercase no-minus-yes cancellation margin is 0.125 at checkpoint dtypes, 0.082024
in stock FP32 and 0.107872 natively. These are thin margins, not evidence of a
wide behavioral preference. The raw capitalization failure remains separate.
Core drop/poll/owned-field probes agree, while an async-cleanup follow-up changes
answer with stock precision. See [experiment design and limitations](docs/NATIVE_DISCRIMINATORS.md).

`cargo run --release --locked --example native_discriminators` records both
original prompts' native logits, stable logprobs, raw greedy output and drain.
`--probes` runs separately labeled interpretation questions. This is an offline
diagnostic with finite/bounds checks and two scalar tests; it changes no server
configuration, fixture expectation, output contract or default decoding policy.


Real-prompt embedding A/B (isolated control build, same native diagnostic):
cancellation no-minus-yes moves **0.108324 → 0.107872**, a **-0.000452** delta;
raw answer stays `No`. Borrowing stays `No.`. This confirms wiring and a small
numerical effect, without establishing a semantic cure. Original fixture gates
remain unchanged. [Measurements and reproducible provenance](evidence/native-discriminators/EXPERIMENTS.md).

1.18.0 — 2026-10-22 — Native margin diagnostic, authorized external stock
reference, indexed-shard loader control, interpretation probes and isolated
real-prompt embedding A/B. Server runtime remains Rust-owned MLX.


## Frozen-suite stock reference

[Design and qualification scope](docs/NATIVE_SUITE_REFERENCE.md) cover all 60
frozen raw/contract/domain executions against unchanged stock mlx-lm, on the
same Combined checkpoint with F32 floating parameters. The comparison is an
offline experiment; the server remains native Rust/MLX, without a Python worker.
The first attempt caught an EOS policy discrepancy: native accepted an extra
terminator. Native now follows checkpoint top-level eos_token_id and explicit
generation overrides, with bounded parsing and malformed-policy rejection.
Original prompts, expectations and output choices remain unchanged.

Reproduce in a new scratch directory with
`cargo run --release --locked --example native_suite_reference -- NEW_SCRATCH`.
Then run `judges/suite_reference.py --scratch NEW_SCRATCH --view INDEX_ONLY_VIEW
--out NEW_EVIDENCE` in the authorized stock MLX environment. Use the exact
index-only symlink view documented in the prior discriminator evidence; the
runner rejects model/view/source drift and incomplete native captures.
Full first-answer vectors stay in scratch; their hashes and comparison aggregates
are retained. Original fixture quality gates and production readiness remain
separate from backend agreement. See evidence/native-suite-reference/.

1.19.0 — 2026-10-22 — Full frozen-suite native/stock capture and comparison;
checkpoint-defined EOS boundary, fail-closed reference provenance and pressure tests.


The completed comparison matches **60/60 exact native/stock trajectories** over
44 unique prompts. Both lanes retain **15/16 raw, 20/20 contracted and 23/24 domain**
quality. The EOS correction leaves all observed outputs/first logits unchanged.
First-answer logit NRMSE still reaches **0.06537** (6.54%); this is not numerical
graph equivalence. Next is layerwise drift localization before wider fidelity or
production claims. [Results and limitations](docs/NATIVE_SUITE_REFERENCE.md).


## Native/stock layer and state localization

The opt-in `native-layer-reference NEW_SCRATCH_DIRECTORY` diagnostic captures the
unchanged s10/r11 prompts, per-layer stages, unified state and logits at each
eight-token prefill boundary. It compares traced and ordinary native execution;
stock observation delegates to unchanged stock module bodies and checks its own
fresh-cache untouched control. This remains an offline experiment with no server
transport/default change. [Design and reproducible scope](docs/NATIVE_LAYER_REFERENCE.md).

1.20.0 — 2026-10-22 — Native/stock layer-state divergence localization and observer controls.

The layer/state experiment localizes the material drift to stock fused SDPA at
the first full-attention layer. On identical operands, the current native FP32
attention is closer to an independent FP64 oracle. An explicitly labeled stock
SDPA-only FP32 control matches all 60 native trajectories and reduces maximum
first-answer logit NRMSE from **0.06537 to 8.76e-7**. Native arithmetic is retained;
this is numerical-profile localization, not unchanged-stock numerical equality
or full-model quality promotion. Both known quality misses remain.

The next [device-state ownership contract](docs/DEVICE_STATE_OWNERSHIP.md) is now
designed, including immutable handles, worker reclamation, resident budgets and
cancellation/branch/teardown gates. The opt-in device-state executor and scheduler
A/B lane are implemented; snapshot serving remains the default. See the
[implementation and measurements](docs/DEVICE_STATE_IMPLEMENTATION.md).


## Completion-owned MLX device state and scheduler smoke

`QwenDeviceExecutor` retains evaluated immutable KV/convolution/recurrent arrays in
an owner/generation-checked native table. Rust forks share one lifetime token;
last-drop reclamation uses a separate nonblocking channel, and only the worker
calls native release. Logical resident slots/bytes are reserved before execution;
failed/cancelled publication retires its version. Shutdown drains native versions
and reports external versions it invalidated. Explicit snapshot export remains
available for offline A/B. This removes full-state staging from the device hot
path, not token/logit transfer or scalar finite checks.

The Combined preservation run covers all 60 frozen executions and 360 steps,
including all logits, layer stages and unified state: observed differences are
zero. Context-512 continuation, branching, pending-receipt cancellation,
slot/byte exhaustion, restart and live-reference teardown are pressure tested.
The original 15/16 raw and 23/24 domain quality misses remain visible.

Run the explicit experimental Rust scheduler smoke with
`cargo run --release --locked -- native-device-smoke NEW_DIRECTORY`.
It compares snapshot/device state through the same immutable weights and scheduler
at concurrency 1 and 3, with monotonic per-token publication timing. Six requests
per window and three authored prompts are a throughput smoke, not autonomous-agent
or network streaming qualification. Native rows remain serial; actual tensor
batching and physical MLX command-buffer limits are unimplemented. No drafting
is active, so speculative acceptance is not applicable. Frozen output equality,
copy counters, native/scheduler drains and original misses remain separate gates.

1.21.0 — 2026-10-22 — Checked native device state, Rust reclamation, explicit
scheduler A/B lane, token timing and full-model pressure/preservation evidence.

The first device implementation regressed (14.43 vs 16.45 aggregate tok/s at one
lane). Consolidating finite checks at the final completion boundary measures
**18.27 vs 16.43 tok/s** at one lane and **18.38 vs 16.68** at three lanes in a
paired six-request smoke. Device TTFT p50/p95 is **306/376 ms** (one lane) and
**978/980 ms** (three). These small fixed-order windows preserve trajectories but
are not a sustained benchmark or network streaming result. Both the regression
and improvement are retained; see the implementation document for full metrics.

The [September–October speculative execution research review](docs/SPECULATIVE_RESEARCH_2026_10.md)
proposes native draft/verify transactions, recurrent-state-safe commit, and separate
exact-prefetch versus approximate sparse-cache experiments. These are design proposals;
no speculation, MTP, page prediction, early exit or new tuning flags are activated.


## Experimental native greedy speculative verifier

The [native verifier implementation](docs/NATIVE_SPECULATIVE_VERIFIER.md) adds
per-position target logits, private Rust cursors and atomic KV/convolution/recurrent
commit using bounded rejected-prefix replay. A request-local suffix drafter exercises
the interface; no trained MTP, production scheduler integration, stochastic sampling,
paging or early exit is activated. Use the explicit `native_speculative_smoke` example.

In the Combined 25-request preservation smoke, every generated trajectory agrees
with its sequential reference. Four authored 64-token code/security probes accept
61/241 proposals (25.31%) and measure 20.05 vs 20.34 decode tok/s: no demonstrated
speedup. These are fixed-order offline probes, not network or autonomous-agent
throughput, completed-task quality, or model qualification. Existing default serving
and original held-out misses remain unchanged.

1.22.0 — 2026-10-22 — Research-grounded opt-in native block verification, Rust
hybrid-state transactions and retained negative-performance retrieval smoke.


## Spec 15 proposer admission and native completion

[Design and measured evidence](docs/SPEC15_DRAFT_ADMISSION.md): retrieval and future MTP/custom plugins share the existing automaton's bounded admission, exact identity, measured cost gate and fixed-point epoch trust decay. Qualification trials reserve capacity before work starts; native commands retain leases independently of cancelled waiters. Failed bonus allocation charges both admitted target calls and publishes zero tokens. Configuration is explicit and opt-in; no trained MTP or serving default is enabled.

On the Combined checkpoint, four cap64 probes preserve all 256 output IDs. Decode-only baseline **20.11 tok/s** versus automaton **20.21 tok/s** is a +0.50% single-window difference, **not an established speedup**. Acceptance is **61/241 (25.31%)**, with **233 target calls / 256 committed tokens (1.0987 tokens/call)**. Cache declared-context coverage remains a separate metric. The empirical gate ended profitable on this short sample; sustained alternating cost/quality windows must precede promotion. TTFT, client inter-token latency, multi-lane streams and completed agent throughput remain unmeasured here.

1.23.0 — 2026-10-22 — Spec 15 proposer arbitration/admission, bounded qualification and probes, epoch trust decay, native completion guards, failure-inclusive target-call accounting, pressure tests and Combined evidence.


Spec 15 phase validation: **136 default / 136 debug-validation / 96 minimal-feature Rust tests**, 10,000 audit cycles, TS 7.1/tsrs and native numerical/pressure gates passed. Default preservation remains bitwise over 60 cases / 360 steps; speculative replay is numerically qualified and does not claim bitwise equivalence. Original quality misses remain unchanged. Source, binaries, configuration and raw results are bound in [the evidence manifest](evidence/spec15-drafts/manifest.sha256).

## Native MTP artifact and tuning plan

The Combined checkpoint contains a 42-tensor mixed-quantization MTP sidecar. Native execution and stateful admission are described in the later sections below. [The tuning plan](docs/NATIVE_TUNING_PLAN.md) records actual CLI controls, proposed unified native configuration, integration order and matched Dspark(2) qualification. The 25.31% result belongs to suffix retrieval, not this MTP head.

Native sidecar ingestion is now available with `cargo run --release --locked -- native-mtp-inspect`. It validates the supported layout and mixed packing, then opens a separate MLX store. This is ingestion only; MTP forward execution and acceptance remain unqualified.

1.24.0 — Native MTP sidecar ingestion: strict supported layout, mixed quantization validation, isolated MLX store and explicit ingestion-only CLI. MTP forward execution remains pending.

MTP ingestion checks passed: **141 default / 141 debug-validation / 96 minimal-feature Rust tests**, strict Clippy/format, TS 7.1/tsrs and the ordered native/kernel judges. [Bound evidence](evidence/mtp-inventory/manifest.sha256) records the real sidecar load; no new throughput result is claimed.

## Device-owned MTP hidden boundary

The opt-in `QwenDeviceExecutor::hidden_block` captures post-normalized activations with the exact target state version. Hidden bytes share the state reservation and completion lifetime; ordinary execution captures none. `hidden_snapshot` is a diagnostic export, not an internal transport. The [native tuning design](docs/NATIVE_TUNING_PLAN.md) records ownership and qualification; the later MTP operator and admission sections describe the current execution path.

Hidden boundary qualification: 1/2/4/8-token matched all-position logits and unified states are bitwise preserved; independent scalar post-norm relative L2 ≤ 7.66e-8. The default frozen-suite gate retains bitwise equality across 60 cases / 360 steps, with existing quality scores unchanged (15/16 raw, 20/20 constrained, 23/24 domain). No MTP draft or speedup is claimed.

1.25.0 — Device-owned opt-in post-norm payload, atomic state/activation lifetime and byte accounting, diagnostic snapshot, scalar normalization and bitwise preservation gates. All 141 default / 141 debug-validation / 96 minimal-feature Rust tests and ordered TS/native/kernel judges passed; context-512 device pressure/recovery passed. [Bound evidence](evidence/native-hidden/manifest.sha256).

## Native mixed-quantization MTP operator

Explicit `QwenDeviceExecutor::open_mtp` now loads the existing sidecar and enables shifted-token prefill and autoregressive draft steps. BF16 fusion/router weights use bounded FP32 matrix-vector dispatch; attention/expert projections retain per-module affine packing. Immutable draft KV/hidden states share target admission budgets but have separate owner IDs and retirement. Scalar CPU probes require `debug-validation`; ordinary startup leaves MTP disabled. This operator is not yet connected to Spec 15 serving or qualified for throughput.

The existing paired Dspark artifact is also inventoried: six draft layers, eight intermediate target taps, learned Markov correction and confidence head. It is a distinct future Spec 15 proposer, not the MTP sidecar or an already wired native backend. [Integration contract and local provenance](docs/NATIVE_TUNING_PLAN.md#existing-dspark-proposer-inventory--2026-10-23) record the required taps and verification gates.

Experimental `mtp_start` / `mtp_decode` now connect the native MTP operator to target greedy verification and authoritative state replay. The real-text gate is `cargo run --release --locked --example native_mtp_decode_smoke -- NEW_DIRECTORY`. This correctness profile excludes known seeds from learned acceptance and counts replay work; it is not yet a scheduler integration or throughput-qualified serving configuration.

1.27.0 — Native mixed MTP projections and immutable draft state, plus a conservative target-verified transactional decoder. The first real-text sequence-completion gate passes widths 1/2/4/8 against sequential greedy output and unified-state checks. It is a narrow correctness smoke, not held-out quality or performance qualification. Full acceptance still pays authoritative replay.

Qualification evidence: [native MTP manifest](evidence/native-mtp/manifest.sha256) binds the operator gates, real-text transactional smoke, default frozen-suite preservation, pressure results and current-source ordered judge. The final judge passed **144 default / 144 debug-validation** Rust tests, strict compiler/Clippy gates, TS 7.1/tsrs, native/kernel checks and GPU capture. Minimal-feature coverage remains 96 tests. Existing held-out model misses remain unresolved.

Accepted-window optimization: experimental MTP decoding now retains a fully accepted target block and synchronizes draft state from its authoritative hidden rows; rejected blocks still replay from the committed parent. Command counts and reused/replayed/forwarded token counts are explicit. The unconditional-replay reference remains available only with `debug-validation`. The focused same-parent replay comparison passes; final hardening evidence is recorded below.

First warmed Rust-boundary pilot: **33.97 tok/s MTP width 4 versus 20.35 target-only (+66.9%)**, with **144/170 learned tokens accepted (84.7%)** and identical output IDs. Four prompts × two reversed-order rounds yielded 256 output tokens per profile. Mean first receipt was slower: **803 ms versus 656 ms**. This is a short, single-lane pilot without HTTP streaming or continuous batching; it is not a matched Dspark result or production promotion. See [measurement scope and reproduction](docs/NATIVE_TUNING_PLAN.md#first-warmed-native-mtp-pilot--observed-2026-10-23).

1.28.0 — Fully accepted target-window reuse, bounded total output receipts, debug replay reference and alternating native-boundary MTP pilot. Rejected unified states still replay from the committed parent.

Accepted-window qualification: same-parent debug replay and sequential-target gates passed widths 1/2/4/8, including output-budget and EOS refusals. The final ordered judge passed **144 default / 144 debug-validation / 96 minimal-feature** Rust tests plus strict Clippy/compiler gates, TS 7.1/tsrs and native/GPU judges. [Bound reuse/pilot evidence](evidence/native-mtp-reuse/manifest.sha256) includes raw timings and the exact experimental scope. Spec 15 MTP admission, streaming latency and sustained multi-lane qualification remain unfinished.

Stateful MTP admission is implemented through `AutomatonMtp` under the existing Spec 15 controller. Seed and learned-token accounting are separate; proposal/verification/synchronization commands retain the admission lease until native completion. Baseline fallback explicitly maintains draft state and charges that cost under a separate profile identity. The real-model cancellation/pressure gate passes; prior pilot timings are not measurements of this adapter.

`cargo run --release --locked --example native_mtp_automaton_smoke -- NEW_DIRECTORY` exercises the real Combined model under `AutomatonMtp`. The focused gate passed exact target-token/state comparison, separate seed accounting, canceled receiver drain, bounded queue fallback and a forced post-verifier draft-sync allocation failure. That failed transaction charged its admitted target command and published zero progress; the parent recovered and shutdown drained to zero bytes. No adapter throughput or production qualification is claimed.

1.29.0 — Stateful Spec 15 MTP admission with known-prefix accounting, opaque prepared branches, command-owned completion guards, failure-inclusive target calls and maintained-state baseline fallback.

Stateful admission qualification: **146 default / 146 debug-validation / 98 minimal-feature** Rust tests passed, together with strict compiler/Clippy gates, TS 7.1/tsrs and native/GPU judges. [Bound admission evidence](evidence/native-mtp-admission/manifest.sha256) records current source, binary, raw controls and exact scope. Actual server-scheduler wiring, streaming, sustained multi-lane qualification and adapter performance measurement remain open.

The shared scheduler now exposes opt-in bounded Rust token streaming via `Engine::submit_stream` and `Request::next_token`, and `ScheduledMtp` (`src/serving/native_mtp_scheduler.rs`) bridges `AutomatonMtp` into the fair `Engine` scheduler. A full stream pauses only that sequence while other lanes continue; calling final `result` drains remaining token events, and orderly shutdown reports an explicit error for an undrained stream that blocks completion. `ScheduledMtp` stages chunked prompts, runs a maintained-state first-token step on prompt completion, and drains verified speculative tokens one per scheduler iteration while bounding proposals by `remaining_output_tokens` and enforcing the 512-token context ceiling on every prefill chunk. Hot-path logit ownership (`block.logits.pop()` replacing 993 KB per-step clones), single-pass fused finiteness/argmax scans, and race-free `Notify` wakeups are now active across `src/serving/`.

1.30.0 — Bounded scheduler token streaming (`Engine::submit_stream`), `ScheduledMtp` shared-scheduler Spec 15 MTP bridge, hot-path logit/argmax and wakeup optimizations, and multi-lane streaming verification in `native_mtp_automaton_smoke`.

## Shared scheduler MTP token streaming

`ScheduledMtp` now connects the Spec 15 MTP adapter to the existing fair Engine. Three real-model streams passed output-ID checks against sequential target generation at exact limits 1/8/16; a backpressured lane allowed another lane to finish, cancellation drained, and native state returned to zero bytes. These are correctness gates, not a multi-lane throughput qualification. Scheduling interleaves request-local rows; kernels are not physically tensor-batched.

Explicit local command (the policy values below are an experimental reproduction profile, not production recommendations):

```sh
cargo run --release --locked -- native-mtp-generate 'Complete: 1, 2, 3,' 8 \
  --draft-width 4 --stream-capacity 1 \
  --qualification-trials 64 --probe-epochs 2 \
  --initial-mass 2147483647 --admission-mass 268435455 --reward-mass 536870911
```

All seven flags are required; duplicates, unknown names and invalid bounds fail before model loading. Output is a typed token-event text log followed by final decoded text, without a Python worker or JSON transport. The CLI uses the designated Combined model, FP32/regular state, up to 128 output tokens, effective context 511, logical in-flight limit 3 and the fixed bounded draft-metadata scaffold documented in the tuning plan. It is not an HTTP server. The CLI opts into one Normal-pressure audit epoch per fully validated scheduler batch, before token publication. This experimental batch clock includes buffered-token batches, drives actual proposer trust decay/probes and refuses payload-cache controllers; no adaptive pressure estimator is active.

1.30.0 — Shared Engine bounded token streaming, explicit remaining-output budget, state-safe MTP scheduler bridge and opt-in policy flags. HTTP transport, physical tensor batching, sustained mixed-workload qualification and unified controller/serving configuration fingerprints remain unfinished.

Streaming checkpoint validation: **153 default / 153 debug-validation / 101 minimal-feature Rust tests**, strict Clippy, TS 7.1/tsrs and native/GPU judges passed. The designated model passed the three-lane correctness gate and eight-token CLI run. [Bound source, commands and raw evidence](evidence/native-mtp-stream/qualification.json). Live audit decay, HTTP and sustained throughput qualification remain open.

Live audit integration: Engine now owns a quiescent `validated_boundary` after whole-batch validation and before token publication. Failure closes admission and releases affected rows without publishing their output. ScheduledMtp opts in only for its exclusively owned draft-metadata controller; other backends retain a no-op default. Native completion guards have ended before the audit. This clock counts validated batches, including buffered publication, rather than target calls or delivered tokens. Shared payload-cache live-set planning and adaptive pressure remain unfinished.

Live audit checkpoint: **154 default / 154 debug-validation / 102 minimal-feature Rust tests**, strict Clippy, TS 7.1/tsrs and native/GPU judges passed. Native three-lane output parity, capacity-one backpressure, cancellation and zero-state drain passed with 18 audit epochs matching validated batch iterations. [Raw evidence and source bindings](evidence/native-mtp-live-audit/qualification.json). No throughput gain is inferred from this correctness gate.

The `native_mtp_scheduler_bench` example measures bounded Rust Engine streams under target-only, MTP with no live audits and MTP with live validated-batch audits. It records one/three-lane cells, two reversed-order rounds, fixed 1,000/1,500/2,000-token macro checkpoints, per-request publication/receiver timings and learned-only acceptance. Every measured output must match the separate target reference prefix. Run `cargo run --release --locked --example native_mtp_scheduler_bench -- NEW_DIRECTORY`; the directory must not exist. This is a repeated short-context workload, not HTTP, physical tensor batching, long-context or broad model qualification. Controller target-call ledger values cover speculative transactions only.

## Shared scheduler stream matrix

Two reversed-order rounds, 2,000 tokens/cell, 24,000 measured tokens total. Repeated short prompts, 64-token request cap, width four, capacity-one streams, FP32 regular state. Resident external Dspark service: shared-host results, not isolated measurements. All output IDs matched target-reference prefixes.

| Lanes | Profile | Aggregate tok/s | Mean TTFT ms | Mean / p95 publication ITL ms | Learned acceptance |
| --- | --- | --- | --- | --- | --- |
| 1 | target-only | 17.253 | 602.0 | 49.11 / 49.53 | N/A |
| 1 | mtp-no-live-audit | 23.930 | 722.3 | 30.72 / 139.18 | 84.53% |
| 1 | mtp-live-audit | 23.915 | 722.1 | 30.75 / 139.42 | 84.53% |
| 3 | target-only | 17.215 | 1766.6 | 143.59 / 149.36 | N/A |
| 3 | mtp-no-live-audit | 23.924 | 1841.7 | 94.80 / 283.86 | 84.53% |
| 3 | mtp-live-audit | 23.735 | 1844.7 | 94.43 / 277.45 | 84.55% |

MTP output is bursty: verified bundles drain through per-token streams, so low mean gaps do not establish uniform token execution. Multi-lane aggregate rate is shared across lanes. This is synchronized-group iteration scheduling, not HTTP, physical tensor batching or open-loop continuous-batching qualification. Macro checkpoints at 1,000/1,500/2,000 tokens, receiver timing, per-round variation and complete ledgers are retained in [raw evidence](evidence/native-mtp-stream-matrix/qualification.json). No speed/quality claim transfers to longer contexts or other models.

Validation: 154 default / 154 debug-validation / 102 minimal-feature Rust tests, metric-unit and strict all-target Clippy, TS 7.1/tsrs and native/GPU judges passed.

Native text streaming is now available through `NativeTokenizer::text_stream()`. It uses stateful decoding, holds incomplete UTF-8 across token IDs, bounds input to 512 IDs, rejects unknown IDs and refuses reuse after error/finalization. Finish checks the canonical complete decode and emits its remaining suffix, including canonical replacement for truncated terminal bytes. Native CLI logs escaped `TEXT_DELTA` records from verified token events and checks their concatenation against final text. These are local diagnostic records, not an HTTP/SSE protocol. HTTP framing, deadlines and disconnect integration remain unfinished.

Text-stream validation: **157 default / 157 debug-validation / 102 minimal-feature Rust tests**, strict all-target Clippy, TS 7.1/tsrs and native/GPU judges passed. The designated tokenizer passed 57 multilingual token-prefix terminations; native CLI deltas matched final model text. [Source-bound evidence](evidence/native-text-stream/qualification.json). HTTP and post-integration throughput remain unqualified.

AMST v1 is the native binary output contract: size-prefixed FlatBuffers with generated Rust/TS bindings, one metadata frame, verified indexed token frames and exactly one Finish/Error. `native-mtp-stream` takes the same seven explicit policy flags as `native-mtp-generate` and emits binary stdout only; configuration and cleanup diagnostics go to stderr. Example: `cargo run --release --locked -- native-mtp-stream 'Complete: 1, 2, 3,' 8 --draft-width 4 --stream-capacity 1 --qualification-trials 64 --probe-epochs 2 --initial-mass 2147483647 --admission-mass 268435455 --reward-mass 536870911 > output.amst`. Inspect with `cargo run --release --locked -- stream-check output.amst` or `npx --no-install tsx ts/stream-inspect.ts output.amst`.

Both parsers enforce frame/string/token limits, strict versions/enums, metadata/sequence/index/timestamp ordering, exact terminal accounting and explicit unfinished EOF. TypeScript structurally verifies bytes and fatal UTF-8 before generated access; leading BOM is preserved. Native CLI waits for scheduler/native drain before Finish and attempts an explicit Error on runtime failure; a broken pipe or partial frame remains a visible accounting gap rather than success. This is file/pipe streaming, not an HTTP listener, deadline implementation, OpenAI API or production-qualified network service.

`stream-check` and `stream-inspect` validate framing: a valid Error terminal is reported as kind 3 and does not establish inference success. Applications must require Finish (kind 2). Token counts describe complete frames accepted by the writer/reader boundary, not end-user acknowledgement. A truncated pipe/network prefix must fail complete-stream validation.

AMST validation: **161 default / 161 debug-validation / 106 minimal-feature Rust tests**, 10 TS tests, TS 7.1/tsrs, strict all-target Clippy, schema regeneration and native/GPU judges passed. Native eight-token generation decoded identically in Rust/TS; a first-token pipe disconnect drained scheduler/native state and both readers rejected its unfinished prefix. The human-readable CLI regression also passed. [Bound evidence](evidence/native-stream-wire/qualification.json). No HTTP, deadline or network throughput claim follows.

## Persistent native loopback HTTP — experimental

The designated Combined model now has a persistent Rust/Hyper HTTP/1 server, native MLX execution, native incremental Unicode decoding and a TypeScript 7.1/tsrs binary client (`ts/http-client.ts`). No Python worker or JSON request/response transport participates. The existing binary CLI remains available. One HTTP request per connection is deliberate; remote serving, TLS/authentication, OpenAI compatibility and production qualification remain open.

```sh
# Run from this checkout; all policy values are explicit, experimental settings.
target/release/rust-server native-mtp-serve 127.0.0.1:8097 1000 8 \
  --execution-profile mtp-audited \
  --draft-width 4 --stream-capacity 1 --qualification-trials 64 \
  --probe-epochs 2 --initial-mass 2147483647 \
  --admission-mass 268435455 --reward-mass 536870911
```

The positional controls are numeric loopback address/port, header/body timeout (1–30000 ms), and connection limit (1–64). POST `/v1/generate` accepts nonempty raw UTF-8 up to 64 KiB with `Content-Type: text/plain; charset=utf-8`, singleton `x-rust-max-new-tokens: 1..128` and `x-rust-deadline-ms: 1..300000`. Tokenized prompt plus requested output is bounded to 512 tokens (scheduler context 511). The deadline begins at handler entry, including body upload and tokenization; synchronous bounded tokenization is checked again before admission. Model preparation/startup is outside that per-request clock.

Responses are `application/vnd.rust-server.amst; version=1`: one metadata frame, token frames, then Finish or Error. HTTP 200 alone never establishes generation success. `GET /health` reports readiness; `GET /v1/info` is exactly one metadata frame, intentionally not a complete generation stream. Host must exactly match the bound numeric authority; Origin, absolute/query targets, content encodings, unknown tuning headers, duplicates and invalid request bounds are rejected. HTTP parser failures may close before application framing starts.

The transport reserves its one output channel slot before consuming another scheduler event; the scheduler token channel is separately bounded. Hyper/TCP add their own buffering, so this is not a claim of one total buffered frame or client acknowledgement. Slow sockets are bounded by request deadline plus 100 ms, and partial headers/bodies have a separate timeout. Disconnect/deadline cancels admission ownership while the scheduler retains in-flight native completion ownership. Errors attempt a bounded terminal send; a disconnected/stalled reader can instead observe an explicitly unfinished stream. SIGINT/SIGTERM stops admission, closes connections and drains producer, scheduler and native ownership before reporting `DRAIN`.

`ts/http-client.ts` exports `generate(origin,prompt,maxNew,deadlineMs,onFrame,signal?)`; callbacks receive validated AMST frames and the promise succeeds only after Finish. AbortSignal cancellation closes the response body. Native publication timestamps in token frames are not HTTP arrival measurements. Existing scheduler throughput evidence cannot establish HTTP TTFT, ITL, acceptance or network throughput. Physical tensor batching, paged attention, native Dspark and broad held-out model qualification remain unfinished.

Reproduce transport checks with `cargo test --locked --test http`, `cargo test --locked full_network_slot`, `npm test`, and, after release build and other GPU judges finish, `python3 judges/native_http_smoke.py`. This last Python program is an offline test driver, not part of model serving.

HTTP validation: **166 default / 166 debug-validation / 111 minimal-feature Rust tests**, 12 TS tests, both TS 7.1 compiler gates, strict all-target Clippy, deterministic schema regeneration and native/GPU judges passed. The actual Combined model matched the prior 16-token reference, three concurrent eight-token streams, and recovery after deadline and disconnect after the first token. Rust/TS readers rejected the unfinished disconnect prefix; the actual TS HTTP client completed, and shutdown reported zero scheduler/native bytes. [Bound evidence](evidence/native-http/qualification.json). The initial driver prompt mismatch and an additional metadata-disconnect control are retained separately. HTTP throughput and broad model/agent quality remain unqualified.

HTTP startup now requires `--execution-profile target|mtp|mtp-audited` alongside the seven existing controls. `target` is the existing native target-only device backend; `mtp` disables live audit; `mtp-audited` enables validated-batch metadata audits. Policies are fixed for the process. Final `DRAFT_LEDGER` diagnostic counters include warmup and all requests in that process; known-seed tokens are counted separately from learned proposals. Production sampling remains inactive.

## Client-observed HTTP pilot

After `cargo build --locked --release`, run `node --import tsx ts/http-bench.ts NEW_DIRECTORY --profiles target,mtp-audited --arrival closed --tokens-per-cell 2000` with no other project GPU judges running. The offline TS driver starts and drains only its own loopback server processes; it never changes the user's Dspark service. It records command/binary identity, host process names/CPU/RSS, metadata, every validated frame (reencoded as AMST), per-token monotonic callback arrival and native publication times, exact-reference parity and each request envelope. JSON files are offline qualification artifacts, not a runtime transport or model worker.

The fixed-order pilot runs target then audited MTP, each with one eight-token warmup and 2,000 tokens at one/three synchronized closed-loop lanes using the four existing short prompts. Final requests truncate to reach 2,000 exactly. Cumulative 1k/1.5k/2k checkpoints count delivered tokens across all streams. Aggregate throughput includes connection/HTTP completion, client framing and between-wave artifact writes. TTFT starts before fetch; post-first rate divides output tokens after each first token by summed per-request first-to-last callback duration. ITL includes tiny gaps between callbacks for coalesced draft bursts, not estimated uniform token timing. Report nearest-rank p50/p95 and native publication ITL separately.

Shutdown acceptance counters are cumulative across warmup and both lane cells. Learned `accepted/proposed` excludes known seeds, while seed attempts are separately recorded. This first pilot has one repetition, fixed profile order, shared-host contention and short contexts. It does not establish continuous batching, deep-context speed, Dspark parity, quality or production superiority. Reverse-order/no-audit and open-loop arrival runs remain necessary.

HTTP pilot results (one fixed order, shared host, short contexts):

| Profile | Streams | Aggregate tok/s | Client TTFT mean ms | Callback ITL mean / p95 ms | Post-first per-lane tok/s |
| --- | --- | --- | --- | --- | --- |
| target | 1 | 17.295 | 601.71 | 48.96 / 49.28 | 20.425 |
| target | 3 | 17.313 | 1753.82 | 143.28 / 147.75 | 6.979 |
| mtp-audited | 1 | 24.056 | 718.24 | 30.55 / 138.58 | 32.732 |
| mtp-audited | 3 | 23.772 | 1726.30 | 96.13 / 279.79 | 10.403 |

Learned acceptance: **2179/2574 (84.65%)**, excluding 868 known-seed attempts; cumulative across warmup and both audited cells. Each cell produced 2,000 exact-reference tokens, with saved 1k/1.5k/2k windows. Both profiles drained zero charged scheduler/native state bytes. **167 default / 167 debug / 111 minimal Rust tests**, 16 TS tests, TS 7.1/tsrs, strict Clippy, schema/native/GPU judges passed. [Bound pilot evidence](evidence/native-http-pilot/qualification.json). These measurements supersede no earlier benchmark scope; continuous batching, deep-context and production quality remain open.

Native compiler/file caches were not reset across profile processes; the preserved failed target warmup may also have warmed those caches. Treat the fixed-order speedup as a pilot observation. Audited MTP worsens single-stream TTFT and p95 token gaps despite improving aggregate throughput; first-token initialization and burst-tail latency remain optimization gates. Three concurrent streams do not demonstrate physical tensor batching or continuous-arrival qualification.

## Reverse-order and open-loop controls

The offline driver now requires explicit ordered `--profiles`, `--arrival closed|closed+open`, and `--tokens-per-cell 1000..2000`. Unknown/duplicate profiles, flags and malformed bounds fail before filesystem or process effects. Run the reverse-order control with:

```sh
node --import tsx ts/http-bench.ts NEW_DIRECTORY \
  --profiles mtp-audited,mtp,target --arrival closed+open --tokens-per-cell 2000
```

Each profile retains the existing warmup and one/three-stream closed-loop cells, then closed+open adds 16 attempts scheduled independently at 250-ms intervals, each requesting 32 tokens. The offered load is 4 requests/s and 128 requested tokens/s; accepted throughput and HTTP 503 rejections are reported separately. The existing Rust/native binary, model, request deadline and connection/admission limits remain unchanged. Every successful stream must match the target reference; every attempt settles before shutdown. Unexpected status, binary Error, missing Finish, transport or parity failure fails the control. Client outstanding requests and metadata-arrival latency are not native lane counts or pure queue time.

`HttpStatusError.status` exposes non-success HTTP status to TS callers; a 503 is not a successful AMST generation. Failed/rejected attempts retain their empty or partial archives without claiming valid Finish. Benchmark controls, exact cell clocks and source hashes are recorded, and shutdown cancels its losing timeout timer. Acceptance counters include warmup, closed-loop and open-loop traffic. No production, general agent quality or physical tensor-batching claim follows from an open-loop smoke.

Reverse-order control results (12,000 exact-reference closed-loop tokens):

| Profile | Streams | Aggregate tok/s | Client TTFT mean ms | Callback ITL mean / p95 ms | Post-first per-lane tok/s |
| --- | --- | --- | --- | --- | --- |
| mtp-audited | 1 | 24.020 | 719.32 | 30.60 / 138.69 | 32.683 |
| mtp-audited | 3 | 23.778 | 1735.76 | 95.99 / 277.61 | 10.418 |
| mtp | 1 | 24.058 | 718.42 | 30.54 / 138.65 | 32.741 |
| mtp | 3 | 24.030 | 1667.05 | 96.96 / 276.73 | 10.313 |
| target | 1 | 17.297 | 601.92 | 48.95 / 49.30 | 20.429 |
| target | 3 | 17.296 | 1752.75 | 143.45 / 147.76 | 6.971 |

Open-loop load was 16 independent attempts/profile at 4 requests/s, 32 tokens/request; these are deliberate overload outcomes, not successful throughput at the offered rate.

| Profile | Completed | Rejected 503 | Successful tokens | Observed tok/s | Successful TTFT mean ms | Client outstanding high-water |
| --- | --- | --- | --- | --- | --- | --- |
| mtp-audited | 6 | 10 | 192 | 19.270 | 3472.19 | 7 |
| mtp | 6 | 10 | 192 | 19.236 | 3497.51 | 7 |
| target | 6 | 10 | 192 | 15.058 | 4269.71 | 7 |

All admitted work matched the target references and finished; independent validation reconciled archives, monotonic clocks, receipt/rejection counters, audit epochs and zero charged scheduler/native state at shutdown. Audited MTP gain at 1 stream(s): first pilot 39.09%, reverse order 38.87%. Audited MTP gain at 3 stream(s): first pilot 37.31%, reverse order 37.48%.

Validation: **167 default / 167 debug / 111 minimal Rust tests**, 22 TS tests, both TS 7.1 compiler gates, strict Clippy, schema/native/GPU judges and independent verifier corruption controls passed. [Bound control evidence](evidence/native-http-controls/qualification.json).

Audit-off is an automaton-clock ablation: it changes trust/admission behavior too, so small speed differences do not isolate audit CPU overhead. Acceptance files include warmup and both traffic types. Compiler/file caches remain shared and unreset; this is one reverse-order repetition. Continuous arrivals were exercised, but physical tensor batching, standalone queue-time telemetry, deep context and broad held-out agent/model quality remain unqualified. Next optimize first-token MTP initialization and burst-tail latency under exact-state rollback gates, then state-safe physical batching.

## Experimental deferred seed

Eager MTP remains the default. `ScheduledMtp::with_deferred_seed()` and optional HTTP `--seed-mode deferred` publish the validated seed from prompt logits before its materialization. A typed SeedPending state retains the actual prefix; the next decode advances that exact seed through existing no_draft, verifies its identity and suppresses duplicate delivery before speculation. `--seed-mode eager` selects existing behavior explicitly. Deferred is rejected for target-only execution before weights load.

A one-token/EOS/canceled pending row can release without seed maintenance. Diagnostic SEED_METRICS distinguish backend prefill receipts (not end-user acknowledgement), advance attempts/completions and pending releases. Controller baseline maintenance is recorded once when it runs; it may lag the earlier seed receipt, so Engine token counts remain authoritative. Shifted MTP prefill still runs eagerly. Native state, cancellation and bounded HTTP smoke gates now pass; it remains experimental because the measured latency tradeoff does not justify changing the default. Lower TTFT alone is not a promotion gate.

Native deferred-seed qualification: `cargo run --locked --release --example native_seed_qualification -- NEW_DIRECTORY` (parent must exist). It checks bitwise target/draft state after identical seed advancement, then four prompts × output lengths 1/2/4/8/64 under alternating eager/deferred ordering and one/three bounded streams, plus forced EOS and post-seed cancellation. Its timing is Rust scheduler publication timing, not HTTP arrival timing; it cannot by itself promote an HTTP speed claim.

Seed advance-completed counts physical maintenance even if a later row failure discards that batch. In such failed batches it may overlap pending releases; these diagnostic categories are not a global token partition. The Engine's validated output/finish accounting remains authoritative.

Deferred-seed results: **2,528 exact-reference tokens / 160 streams**, four bitwise target/draft primitive comparisons, forced EOS, post-seed cancellation and bounded HTTP parity/deadline/disconnect/recovery passed. These Rust publication measurements pool two alternating orders with lengths 1/2/4/8/64; they are separate from the earlier fixed-length HTTP throughput matrix.

| Streams | Seed mode | Aggregate tok/s | Rust TTFT mean ms | First-to-second mean ms | Mean of cell ITL p95 ms |
| --- | --- | --- | --- | --- | --- |
| 1 | eager | 13.343 | 717.80 | 108.40 | 138.84 |
| 1 | deferred | 13.431 | 664.61 | 164.25 | 145.65 |
| 3 | eager | 13.374 | 2001.78 | 259.53 | 187.59 |
| 3 | deferred | 13.469 | 1855.15 | 379.60 | 271.68 |

TTFT falls roughly 7%, but the first-to-second gap and tail worsen; aggregate throughput changes by less than 1%. **Keep eager as default.** Deferred HTTP smoke is functional evidence, not a network speed claim. Current regression gates: **172 default / 172 debug / 111 minimal Rust tests**, 22 TS tests, TS 7.1/tsrs, strict Clippy, schema/native/GPU judges. [Bound seed evidence](evidence/native-seed/qualification.json). Next design state-safe physical batching, then native paging/KV and custom Dspark; broad held-out quality remains unqualified.

## Typed batch transaction boundary

`serving::batch_transaction` now separates validated preparation, scalar execution and all-row commit. The target ScheduledDevice adapter uses this boundary for snapshot/device state. A PreparedBatch retains an exclusive borrow of the exact committed map plus cloned parent leases; only a fully validated CompletedBatch can consume that borrow and replace all parents. Dropping or failing a batch releases provisional states and preserves committed parents. Engine completion ownership remains responsible for dispatched native work through cancellation.

Geometry cohorts describe compatible kind/position/token-count rows without changing scalar input order. They are planning metadata, not packed GPU rows. No physical tensor batching or speed gain is claimed, no tuning flag is added, and the MTP/SeedPending path is unchanged. Native graph batch-one reshapes and unified attention/convolution/recurrent state still require a separate graph/ABI implementation before physical mode can be enabled. See the stage-1 preregistration and stage-2 gates in [the tuning plan](docs/NATIVE_TUNING_PLAN.md).

Transaction checkpoint validation: **180 default / 180 debug Rust checks** (including the exclusive-map-borrow compile-fail gate), **118 minimal Rust tests**, 22 TS tests, TS 7.1/tsrs, strict Clippy and schema/native/GPU judges passed. Native target HTTP passed 48 archived exact-reference tokens plus the eight-token TS client, one/three lanes, deadline, disconnect/recovery and zero charged native state at drain. [Bound transaction evidence](evidence/native-batch-contract/qualification.json). No throughput improvement or physical tensor execution is claimed.

## Native physical decode prototype

The explicit Rust `QwenDeviceExecutor::decode_batch` API runs one batch-shaped target graph for 1–3 equal-position, one-token device rows. `submit_decode_batch` queues owned work synchronously and returns a completion future; dropping that future does not release in-flight parents or native permits before completion. Every child conservatively charges the entire packed B-row state backing, including after sibling release. The limit is logical state accounting; weights and transient workspace are reported separately through MLX memory counters.

The scalar target scheduler and HTTP profiles retain their existing selection; this prototype has **no server flag yet**, and MTP/SeedPending rows are excluded. The first native gate compares all logits and all 80 unified state arrays against scalar calls across four prompts, sizes 1/2/3 and four continuations, plus reverse ordering, pressure recovery and dropped-result cleanup. Controlled first-token branch perturbations exercise different lane states; this is numerical/state qualification, not held-out text quality or throughput qualification.

Reproduce with `cargo run --locked --release --example native_physical_batch -- NEW_DIRECTORY` (parent must exist). The gate uses the designated Combined checkpoint, 32 native slots and an explicit 2 GiB conservative logical-state budget; this does not change server defaults. [Design, charge model and promotion gates](docs/NATIVE_TUNING_PLAN.md).

Native prototype gate passed **96 full-logit/unified-state row comparisons** with exact selected-token parity. Maximum absolute drift: **1.2397766e-05 logits / 1.9073486e-05 state**; maximum NRMSE: 1.2277146e-06 / 4.1213842e-07. All 16 B=1 comparisons were bitwise equal; B>1 uses the explicitly preregistered FP32 bounds, not bitwise equality. Reverse-row state/logits, pressure recovery, sibling charge and dropped-receiver drain passed. Native MTP widths 1/2/4/8 retained transactional controls across 62 emitted tokens.

Final gates: **181 default / 181 debug Rust checks**, **118 minimal tests**, 22 TS tests, TS 7.1/tsrs, strict Clippy and full schema/native/GPU judges; **120,035 C ABI checks** under ASan/UBSan (upstream MLX uninstrumented). [Bound native batch evidence](evidence/native-physical-batch/qualification.json). The scheduler/HTTP path remains scalar; next wire explicit physical routing and telemetry, then measure performance.


## Opt-in physical target scheduling

`native-mtp-serve` accepts `--tensor-batching scalar|physical` alongside the existing required execution profile and seven explicit policy flags. Default is scalar. Physical mode requires `--execution-profile target`; MTP combinations fail before model loading. Equal-position, positive-position, multirow target decode cohorts execute one packed graph. Prefill, singletons and incompatible geometry fall back to scalar. Responses retain request order and all cohorts validate before the parent map commits. MTP, deferred seed and per-layer synchronization are unchanged.

Physical mode explicitly increases both logical state budgets to **2 GiB** and reserves **260,505,600 bytes per lane** to account conservatively for packed backing retained by row views. Scalar mode retains its 1 GiB budget and original execution order. These are logical resident reservations, not process memory ceilings; weights and transient MLX workspaces are additional. Shutdown `BATCH_METRICS` reports successfully completed `packed_calls`, `packed_rows` and `scalar_calls`, including provisional results later rolled back. They are adapter completion observations, not committed-token counts or a global profiler.

Reproduce the bounded functional check with `python3 judges/native_physical_http.py NEW_EVIDENCE_DIRECTORY` after `cargo build --locked --release`. It requires actual packed calls, exact recorded scalar token parity at one/three lanes, deadline, disconnect/recovery, Rust/TS AMST readers and zero charged state at shutdown. This is experimental FP32 model execution; it does not qualify MTP packing, held-out agent quality or a speed improvement. Native post-reservation fault injection and sustained 1k/1500/2k scalar/physical benchmarks remain promotion gates.

Final scheduler gate: **185 default / 185 debug Rust checks**, 121 minimal tests, 22 TS tests, TS 7.1/tsrs, strict Clippy and schema/native/GPU judges passed. The final HTTP run recorded **7 packed calls / 21 rows**, exact scalar reference tokens and zero charged state at drain. [Bound scheduler evidence](evidence/native-physical-scheduler/qualification.json). Performance windows and native injected-fault promotion gates remain open.

## Physical target throughput smoke

The offline TS benchmark now distinguishes `target` (explicit scalar) and `target-physical` (explicit physical) while both execute target-only inference. Example: `node --import tsx ts/http-bench.ts NEW_DIRECTORY --profiles target,target-physical --arrival closed+open --tokens-per-cell 2000`; reverse the profile order into another new directory. Each cell archives exactly 2,000 reference-matching tokens with cumulative 1k/1500/2k arrival windows, at one and three lanes. It also retains independently scheduled open arrivals, bounded rejection and completion-owned native packing counters. Warmups, shared caches, logical budget differences and sequential lane-cell order are disclosed confounds. Draft acceptance is N/A with speculation off.

Verify every saved frame, timing calculation, reference token, receipt and packing counter with `python3 judges/physical_throughput_verify.py DIRECTORY`. Closed waves are not continuous batching; open arrivals exercise admission but do not qualify sustained heterogeneous packing. See the preregistration in [the tuning plan](docs/NATIVE_TUNING_PLAN.md). Results will be bound to the unchanged native binary and exact benchmark sources.

## Measured physical target throughput

Apple M5 Pro, 48 GiB; designated Combined checkpoint, speculation off, in-flight limit 3, prefill chunk 8. Two profile orders, one/three lanes, 2,000 exact-reference tokens per cell: **16,000 closed-loop tokens**, plus independently scheduled open-arrival pressure. Native binary unchanged from the qualified scheduler checkpoint.

| Execution | Lanes | Overall tok/s | Post-first tok/s per lane | TTFT mean ms | ITL p95 ms |
|---|---:|---:|---:|---:|---:|
| target | 1 | 16.61 | 19.61 | 625 | 54.5 |
| target | 3 | 16.96 | 6.84 | 1796 | 158.1 |
| target-physical | 1 | 17.08 | 20.19 | 612 | 51.8 |
| target-physical | 3 | 18.72 | 7.75 | 1803 | 158.3 |

Three-lane physical/scalar changes were **+11.65% / +9.15%** in the two orders. These are observed short-context results, not confidence intervals or production promotion. Single-lane no-packing controls also vary, so do not assign this entire difference causally to tensor packing. Draft acceptance is **N/A**. TTFT includes request queue/prefill; per-lane decode excludes its first token; overall throughput includes the full timed cell. Callback gaps can differ from native publication gaps; both and all 1k/1500/2k windows are archived.

Packing is opportunistic and its counters cover whole profile runs, including warmup/open arrivals. Logical state reservations increase in physical mode; no process-memory savings are claimed. Open arrivals test bounded admission, not sustained heterogeneous batching. Keep scalar default. Next target packing coverage for unequal positions, prefill/first-token latency and a separately controlled per-layer synchronization ablation. [Bound throughput scorecard](evidence/native-physical-throughput/qualification.json).

Throughput checkpoint regression gates: **185 default / 185 debug Rust checks**, **23 TS tests**, TS **7.1/tsrs**, strict Clippy and schema/native/GPU judges passed. Independent Rust archive validation and offline timing/counter corruption controls passed for both orders. All servers drained; native binary hash remained unchanged across measurement and regression. The measured throughput is not a hardware ceiling: source audit finds 40 per-layer eval/synchronize boundaries, 80 full-state finite reductions and 993,280 bytes of logits exported per scalar step. Attribute their costs with profiling before changing validation or claiming a compute/bandwidth limit.


## Experimental native layer completion groups

The target-only server accepts `--layer-group 1|4|10|40` (default 1). This groups native MLX layer completion boundaries; FP32 model arithmetic, full state-finiteness checks, CPU logits, immutable state leases and final completion-before-publication remain unchanged. It applies to both scalar and physical target decode. Nondefault groups are refused for MTP before model loading. Trace/snapshot reference operations retain the original per-layer boundary. This is separate from the integer-only custom Metal path and the inactive production sampling proposal.

Design and promotion gates: [native tuning plan](docs/NATIVE_TUNING_PLAN.md). Offline qualification: `cargo run --release --example native_group_qualification -- NEW_DIRECTORY 4`; packed-state gate: `cargo run --release --example native_physical_batch -- NEW_DIRECTORY 4`; cancellation/context pressure: `cargo run --release --example native_device_pressure -- NEW_DIRECTORY 4`. Each command runs only the designated Combined checkpoint through Rust/native MLX. Evidence lives under `evidence/native-layer-groups/`. The TS 7.1 benchmark accepts optional `--layer-group 4` alongside its explicit profile/order/arrival/window flags and verifies the group in stream metadata.

The 100+ generated tok/s and >=90% learned draft acceptance targets remain unqualified. Completion grouping is the first isolated performance experiment; it does not establish efficient speculative verification, heterogeneous continuous batching or held-out model quality.


### Native fused recurrent candidate

`--recurrent-kernel reference|fused` is a separate target-only experiment, default `reference`. The fused candidate calls the native MLX 0.32.4 C++ gated-delta primitive with the existing normalized q/k, decay, beta and FP32 state. It does not use a Python worker, change attention/quantization, or enable speculation. Full diagnostic/snapshot controls retain the original arithmetic. The three qualification examples above accept a final `fused` argument, e.g. `cargo run --release --example native_group_qualification -- NEW_DIRECTORY 40 fused`. Do not infer full-model or throughput qualification from the standalone `judges/fused_delta.cpp` component judge.

The offline report reader `python3 judges/layer_groups_report.py` checks saved exact token streams, gate limits and timing/accounting fields. It does not independently recompute GPU arrays from the compact numerical observations. Performance controls must run without concurrent regression jobs; the first control and its early repeat are retained with that confound rather than used as clean speedup evidence.

### First fused/grouped server measurement

Combined checkpoint, M5 Pro 48 GiB, **target-only**, FP32 model lane, physical batching, `--layer-group 10 --recurrent-kernel fused`; context 511, prefill chunk 8, in-flight 3. One fresh candidate run, independently checked against raw streams and timing/accounting; no matched-reference speedup claim.

| Lanes | Aggregate tok/s, including prefill | Post-first decode tok/s per lane | Mean TTFT | Mean / p95 callback ITL |
|---|---:|---:|---:|---:|
| 1 | 22.28 | 25.78 | 418 ms | 38.79 / 40.28 ms |
| 3 | 25.01 | 10.14 | 1,223 ms | 98.64 / 119.38 ms |

Exactly 4,000 closed-window tokens plus 192 open-arrival and eight warmup tokens matched the frozen reference. The 1k/1500/2k macro windows are retained. Open pressure admitted six requests and rejected ten with 503; the benchmark had zero failed/canceled requests and drained all ownership. Actual packed completions: 308 calls / 616 rows; scalar completions: 4,064 across the whole run. Peak MLX memory was 20,363,248,360 bytes (~18.97 GiB), separate from the 2 GiB logical state budget. Draft acceptance is **N/A** because speculation was off. Closed waves are not continuous batching.

Native gates: all group-only reference comparisons were bitwise equal. The fused candidate preserved exact frozen tokens and passed 63 full-logit/unified-state comparisons (max absolute error: logits 1.48e-5, state 2.29e-5), 96 packed-row comparisons, row permutations/lease pressure/canceled-receiver reclamation and context-512 queue/cancellation/restart pressure. Fused arithmetic is not bitwise identical to the reference. Regression: 188 default and 188 debug-validation Rust tests, 25 TS tests, TS 7.1/tsrs, Clippy, and adversarial offline readers passed. Broader held-out quality and 100+ tok/s / >=90% acceptance remain unqualified.

[Bound candidate scorecard](evidence/native-layer-groups/qualification.json) · [native observations](evidence/native-layer-groups/summary.json) · [next design and gates](docs/NATIVE_TUNING_PLAN.md). Next: measure graph-construction versus completion wait, then qualify persistent compiled native decode blocks and the corresponding speculative verifier.

## Native execution attribution experiment

Target HTTP accepts `--execution-timing off|on`, default off. Native cumulative counters distinguish host graph construction/bookkeeping, existing eval/completion waits, validation/export and forward wall time; they add no GPU barriers. Eval wait includes dispatch and is not GPU-only time. Snapshot/trace controls are excluded, while scalar and packed candidate forwards are counted. These counters record attempts/completions, not committed tokens or drafter acceptance. The offline group qualification example accepts a final `off|on` argument and stores separate prefill/decode counter deltas. Design and gates are recorded in `docs/NATIVE_TUNING_PLAN.md`; performance and production promotion remain unqualified until measured.

`--graph-mode eager|compiled-decode` is an additional target-only experiment (default `eager`). Compiled mode owns a bounded cache of 30 recurrent-layer functions for each B=1/2/3 geometry, at most 90 entries. Activations and convolution/recurrent parents are explicit inputs; request state and attention positions are never captured. Prefill and attention remain eager. GPU is required, and the presence of `MLX_DISABLE_COMPILE` refuses compiled mode even if its value is `0`. Snapshot/trace controls retain original arithmetic. Cache lifetime is bounded by the worker's immutable weight owner.

The native example syntax is `native_group_qualification NEW_DIRECTORY GROUP [reference|fused] [off|on] [eager|compiled-decode]`. The TS HTTP benchmark accepts the corresponding `--execution-timing off|on --graph-mode eager|compiled-decode` flags, forwards them to the server and checks actual receipt metadata. Nondefault controls refuse MTP profiles before model load. Warm native timing follows numerical qualification and excludes cold compiler startup; neither is an HTTP performance claim.

Compiled candidate observations: 63 scalar numerical comparisons and all four frozen 64-token streams passed; warmed native decode was **25.77 tok/s**. The first compiled decode took **1.404 s** while creating 30 function entries; this is separate from warm timing and is not model-load TTFT. The unchanged 60-case suite preserved every selected token and its existing **58/60** task result (15 raw, 20 anchored, 23 domain successes), not 60/60 quality. Packed B=1/2/3 and context-512 cancellation/queue/restart gates passed with no hot-path state upload/export. These observations show compatibility, not a material speed gain. Next is the explicitly diagnostic operator-attribution experiment in the design plan; the 100+ tok/s and >=90% speculative-acceptance targets remain open.

Live compiled target-physical HTTP also passed single/three-lane parity, deadline and disconnect/recovery, the real TS client, both stream readers and zero ownership drain (7 packed calls / 14 rows, 60 B1/B2 function entries). `python3 judges/compiled_gate_report.py evidence/native-compiled-decode` audits the retained gates; `compiled_execution_report.py REPORT.json` checks frozen timing and compiler/profiler accounting. These are functional and observation-integrity gates, not a claim of higher server throughput.

Fresh eager controls at the same group-10/fused setting measured **26.00 tok/s timing-off** and **25.94 timing-on**; the single ordered pair differed by 0.25% in elapsed decode time. This is an overhead observation, not a statistically established cost or speedup. The fresh timing-on profile averaged **0.861 ms graph/bookkeeping, 36.594 ms eval/completion wait, 0.018 ms validation/export** per native forward. Compiled timing-on remained 25.77 tok/s and stays opt-in. Regression passed 191 default + 191 debug-validation Rust tests, 26 TS tests, 38 adversarial offline reader tests, TS 7.1/tsrs, all-target Clippy, formatting and the timing ASAN/UBSAN judge. [Compiled-path scorecard](evidence/native-compiled-decode/qualification.json).

## User-edit audit and operator diagnostic (in qualification)

The current experimental edits cache immutable weight transforms, add separate fused SDPA, compile attention-layer post-MoE blocks, capture hidden rows with final-token-only logits, and gate deeper MTP proposals by a measured logit margin. Audit repairs retain full state finite checks, make timing on/off use identical completion boundaries, bound and count both compiler caches, preserve the independent snapshot control and make MTP flags/metadata agree. Larger native ABI context bounds do not qualify or expose long-context serving; Rust IR/scheduler admission remains bounded at 512.

New explicit controls: `--attention-kernel reference|fused` defaults to reference; `--operator-profile off|stages` defaults off. The latter is a deliberately serialized diagnostic, supported only for target/scalar/eager with execution timing off. It records construction and eval/completion-wait intervals for 19 stages, not GPU timestamps or production throughput. Qualification and failure observations are retained under `evidence/native-edit-audit`; no tuning default is promoted on an unsuccessful numerical gate.

Audit smoke (2026-10-23): group-40 / fused recurrence / compiled decode / **reference attention** passed all 63 strict full-logit/state comparisons and all 256 frozen generated tokens. Single-lane native executor measured **25.18 decode tok/s**, **39.71 ms mean inter-token interval**, and **423.80 ms mean TTFT** across four prompts. This is not an HTTP, continuous-batching, or statistical speedup claim. The otherwise identical fused-SDPA candidate failed **63/63** numerical comparisons despite matching frozen tokens; it remains experimental and is not the default. Exact commands, raw failures, rebuilt binary hashes and the successful control are retained in [audit evidence](evidence/native-edit-audit/qualification.json). These runs do not establish the 100 tok/s or 90% learned-acceptance targets.

MTP audit: eager smoke passed widths 1/2/4/8, committed-state parity and immutable-parent checks. It accepted 32/32 learned proposals across four transactions per width on a single counting prompt; this is **not held-out acceptance or speculative throughput qualification**. The compiled-MTP attempt produced no completed report after approximately four minutes and was terminated; the sampled stack and failed status are retained. `open_mtp` therefore defaults to eager, while configured compilation stays explicit. Deeper proposal margin remains the experimental fixed 1.25-logit threshold, not a tuned production policy.

The 19-stage serialized diagnostic also passed 63 numerical comparisons, 256 frozen tokens and exact stage-count/accounting gates. Its largest isolated stage was MoE up/gate projection, followed by MoE down projection. Those forced-wait intervals are **perturbing attribution**, not additive production latency; the next optimization target is MoE projection/dispatch, with production A/B required before any gain claim.

Physical batch regression at group 40 / fused recurrence / compiled decode passed all **96 rows across batch sizes 1/2/3**, including complete-logit/state comparisons and zero native residents at drain. This is numerical/transaction qualification, not concurrent HTTP or throughput qualification. Final regression: 193 default + 193 debug Rust tests, 26 TS tests, 41 offline tests, TS 7.1/tsrs, all-target Clippy and ABI/timing sanitizers. Next gates: isolate the compiled-MTP evaluation stall, optimize MoE projections against the reference-attention control, then rerun HTTP single/multi-lane TTFT/ITL/acceptance and held-out quality.

## Complete tuning command index

[Command flags and tuning table of contents](docs/COMMAND_FLAGS.md) documents native server kernels, graphs, GPU token receipts, scheduler controls, draft automaton policy, numerical/validation profiles, KV layout, environment/build controls, qualification commands and benchmark windows. Implemented flags, fixed configuration and proposed controls are distinguished explicitly. Tonight's kernel experiment retains reference expert dispatch by default: global sorted dispatch passes numerical smoke but regresses single-lane performance. GPU token receipts remain opt-in until end-to-end gates pass.

## Kernel hardening and measured throughput (2026-10-24)

Fixed context-cap MTP byte accounting and the component judge’s full-KV snapshot geometry. Default multirow dense-head execution failed strict chunk/serial parity; rowwise dense projections now pass sizes1–8, branch/cancellation pressure and the512-position bound without changing tolerances. Typed GPU token receipts are wired into the target scheduler with constrained-choice fallback and finite total-order selection. Reference expert dispatch and eager MTP remain defaults; sorted/packed expert candidates regressed throughput. Proposed random production sampling stays inactive.

Final repaired width4 HTTP smoke: **36.10 generated tok/s end to end, 49.83 post-first decode tok/s, 496.07 ms mean TTFT, 96.42% cumulative learned acceptance**. Three scalar streams deliver36.22 aggregate tok/s. Four thousand exact-reference closed-loop tokens and bounded overload/drain passed; proposer + baseline commits reconcile to all4,264 archived tokens including warmup/open traffic. This is short-context qualification, not broad agent/production readiness; **150 tok/s is not achieved**. [Scorecard, failures and next gates](docs/KERNEL_THROUGHPUT_SCORECARD.md) · [Complete tuning flag TOC](docs/COMMAND_FLAGS.md).

Hardening gates also passed eager committed-state parity at widths1/2/4/8. HTTP MTP now rejects unqualified nonpower windows before loading weights; the earlier width6 timeout and the180-second compiled-group4 failure remain recorded. Neither experiment is promoted.

Compiled-MTP diagnosis: the correctness example now records flushed phase progress separately from its final numerical report, so a bounded failure identifies the unfinished operation. See `docs/NATIVE_TUNING_PLAN.md`; a journal or completed phase does not qualify serving or throughput.

Compiled-MTP ownership repair: materialize each layer’s immutable weight payloads before tracing so compiled shapes share allocations. Group4/40 state gates and compiled component/pressure gates pass; see [design, evidence and alternatives](docs/COMPILED_WEIGHT_SHARING.md). HTTP benchmarking now accepts explicit compiled MTP while eager remains the default.

Latest matched controls: eager **37.05 single /37.00 three-stream aggregate E2E tok/s**, **96.42% learned acceptance**; repaired compiled36.29/35.31,96.49%. Each passed4000 frozen closed-output tokens and bounded overload/drain. Eager remains default;150 tok/s remains unmet. Full results and next discriminator: [compiled-weight sharing](docs/COMPILED_WEIGHT_SHARING.md).

Next discriminator: opt-in `--features mtp-phase-timing` records Rust-boundary MTP phase costs for offline attribution. Default builds retain no phase timers. This diagnostic is governed by `docs/NATIVE_TUNING_PLAN.md` and does not change inference arithmetic or production defaults.

Latest kernel investigation: [MTP phase costs](docs/MTP_PHASE_COSTS.md) attributes70.86% of successful Rust transaction envelopes to target verification. The opt-in diagnostics preserve frozen outputs; packed up/gate projection is not promoted (47.62 versus48.04 warmed decode tok/s,60.79% extra peak MLX memory). These are native API diagnostics, not new HTTP throughput numbers; the last verified eager HTTP result remains37.05 single /37.00 aggregate tok/s. Full tuning controls: [command flag index](docs/COMMAND_FLAGS.md).


## Native verifier throughput continuation (2026-10-24)

The continuation branch starts from `feat/jet-engine-256k-fused`, rather than the older `main`. The new opt-in `--attention-kernel batched-reference` computes causal query rows together using FP32 products/reductions; scalar snapshot controls stay independent. This bounded experiment supports context 512 and preserves full validation. `ExecutionTuning::batched_reference_attention` is the corresponding native API selector; combining it with fused SDPA is refused. The TS benchmark forwards the selector and checks actual stream metadata.

Fused MTP verification now selects every row on device with the existing IEEE total-order rule, checks the entire logits tensor (including rejected suffixes), and exports final-row logits plus row token IDs. The scheduler/controller passes its already-bound proposals to the native commit entry point, preserving proposal identity and attempted-target-call accounting. Draft preparation/refresh retain the selected full hidden/KV finite checks. Budget refusal precedes graph construction, and both output handles roll back together on failed publication. These changes preserve the learned-proposal/margin policy; they do not establish a speedup by themselves.

Design, numerical gates, evidence and remaining integration boundaries: [throughput completion](docs/THROUGHPUT_COMPLETION.md). Native DSpark target taps/backbone and TurboQuant attention payload execution remain unfinished. `MetaAutomaton` page/memory descriptors are bookkeeping, not a working codec, native DSpark model, physical offload, or long-context qualification. No doubled-throughput or seamless-pairing claim is made until matched end-to-end and model-quality gates pass.

The user-selected Koopah snapshot is now covered by `native_dspark::DsparkArtifact`: strict 75-tensor BF16 geometry, matching six-layer config/taps/Markov/confidence contracts, contiguous payload bounds, duplicate-key refusal and full weight/config SHA-256 identities. Run `cargo run --locked --release --example native_dspark_inventory -- SNAPSHOT NEW_REPORT.json` for read-only artifact qualification. This is ingestion validation; native DSpark execution, target-tap indexing and TurboQuant integration are still unqualified. The clarified combined serving requirement is **at least 125 tok/s**, with acceptance retained; single-stream and aggregate rates must be reported separately.

A standalone C++ control is available to isolate native kernel costs from Rust/Tokio/TS serving: export the checked, frozen four-prompt plan with `native_cpp_plan`, build with `scripts/build_native_cpp_bench.sh OUTPUT_BINARY`, then run `OUTPUT_BINARY PLAN NEW_REPORT.json`. It exercises the existing kernels directly, with full validation, exact frozen token checks, alternate target/MTP order and zero state drain. It is not the user's separate C++ fork, and it does not execute DSpark or TurboQuant.

Current proof result (2026-10-24): standalone C++ MTP reached **52.74 warmed decode tok/s**, accepting **166/172 learned proposals (96.51%)**, with frozen output checks and zero state drain. Current HTTP measured **35.18 single / 34.37 three-stream aggregate E2E tok/s**, **96.49% learned acceptance**, 2,000 frozen closed-loop tokens and bounded overload. These runs do not execute native DSpark/TurboQuant and do not meet the **125 tok/s combined gate**. Width eight lost acceptance (89%); batched-reference attention was slower, so neither is promoted. Full scope and raw evidence: [completion design](docs/THROUGHPUT_COMPLETION.md).

Preservation checkpoint: `codex/throughput-dspark-turboquant` retains this checkout's Rust/native throughput experiments and evidence. The separate C++/DSpark implementation is on `codex/cpp-dspark-kernel-proof`; resume that branch using its worktree-root handoff.md. Neither checkpoint promotes experimental throughput or combined125 tok/s qualification.

## Nemotron-H checkpoint admission

`cargo run --features native-mlx -- native-nemotron-admit ABSOLUTE_CHECKPOINT_DIRECTORY` validates the declared 52-layer hybrid architecture, 4-bit group-64 quantization, required tensor names, and immutable shard manifest. This is checkpoint admission only; it cannot execute inference or serve chat. The native executor and parity gates remain in [the migration design](docs/NEMOTRON_H_MIGRATION_DESIGN.md). Keep the qualified oMLX path live until those gates pass.

## v2.0.0 — runtime split and vllm-metal baseline (2026-11-18, PROPOSED)

Repository version 2.0.0 (Cargo `rust-server`, npm `apple-native-rust-server`, git tag `v2.0.0`) marks the start of the Rust-scheduler / C++-engine line. No runtime behavior changed in this version; it adds design, a frozen preregistration, and archived literature.


Owner decision 2026-11-17: Rust/tokio owns scheduling; a model-agnostic C++ engine owns execution. Design, interface and gate order: [runtime split design](docs/RUNTIME_SPLIT_DESIGN.md). The external control arm is vllm-metal, preregistered in [B0 baseline preregistration](docs/VLLM_METAL_BASELINE_PREREGISTRATION.md) (owner-approved and frozen 2026-11-17: GPU memory utilization 0.80, max output tokens 4096). Cited literature is archived in Qdrant Edge (`scripts/ingest_runtime_split_sources.py`, receipt under `evidence/research-ingest/`). Nothing here is implemented or measured.
