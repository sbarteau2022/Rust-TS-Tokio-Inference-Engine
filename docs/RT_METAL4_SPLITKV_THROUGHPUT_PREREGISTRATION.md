---
title: "Preregistration: Metal 4.1 int4+E8M0 Split-KV vs exact bf16 decode attention (kernel throughput)"
document_type: "research"
version: "1.0.0"
date: "2026-11-29T21:00:00Z"
implementation_date: null
author: "Claude for Stewart Barteau"
reviewers: []
status: "frozen"
related_files:
  - {path: "native/rt/rt_metal4_tensorops.mm", lines: null, role: "primary"}
  - {path: "native/rt/tests/bench_m4_splitkv_vs_sdpa.cpp", lines: null, role: "test"}
  - {path: "native/rt/tests/run_m4_splitkv_bench.sh", lines: null, role: "test"}
---

# Question

At the Qwen3.6Cyber full-attention decode shape, is one layer's attention faster with the Metal 4.1
2-stage Split-KV over int4 + FP8 E8M0 K/V than with the exact bf16 path the engine uses today (Arm B)?

This is a kernel microbenchmark. It does not measure end-to-end tokens/s, model accuracy of int4 K/V,
or the cost of quantizing new K/V on write (no quantize-on-write kernel exists yet).

# Preconditions (all must hold or the run is not admitted)

1. Parity suite green in the same build: `rt_m4_bench` reports 10/10 PASS (matmul, MoE, Split-KV C1-C7, GDN).
2. Per-ctx sanity: after one call on identical values (int4 x 2^e values are exact in bf16), the M4 output
   and the B0 output agree within 2% of max|B0 output|. Otherwise that ctx is INVALID.
3. Environment gate, checked at start and end of the run and written to the receipt: on AC power;
   1-minute load average < 3.0; no other process above 50% CPU. Failing runs are labelled ENV-INVALID
   and never reported as results.

# Shape (fixed)

Hq = 16 query heads, Hkv = 2 KV heads (GQA group 8), head_dim D = 256, L = 1, batch 1 (from
`~/models/Qwen3.6Cyber/config.json`). Context lengths ctx in {512, 2048, 8192, 32768, 131072}
(131072 = the serve context window).

# Arms

| arm | what runs | storage |
|---|---|---|
| B0 | `mx::fast::scaled_dot_product_attention` only, K/V resident | bf16 (1, 2, ctx, 256) |
| B1 | engine Arm B pattern: `concatenate(past, new)` for K and V, then SDPA, every call | bf16 |
| M4 | `rt_m4_splitkv_int4_stage1` + `rt_m4_splitkv_reduce`, both KV heads, one MTL4 pass | int4 + E8M0 |

MLX 0.32.5 (vendored), Metal 4.1 / macOS 27.2.1, Apple M5 Pro 48 GB. Same Q/K/V values in all arms.

# Modes and metrics

- single: one call, submitted and waited on, wall clock (includes CPU submission).
- chain32: 32 dependent calls (the output of call i is the query of call i+1) in one submission or
  one `mx::eval`, wall clock / 32. This approximates per-layer cost inside a step graph.
- M4 additionally reports GPU time per call from MTL4 commit feedback (chain32 GPU span / 32).
- Statistics per arm x mode x ctx: median, p10, p90 in microseconds; effective K/V GB/s =
  K/V bytes read / median time (bf16: 2 * Hkv * ctx * D * 2 B; int4: 2 * Hkv * ctx * D / 2 B +
  scales 2 * Hkv * ctx * D / 32 B).

# Procedure

Per ctx: build inputs once (seeded), sanity check, warmup (20 single + 5 chain32 per arm), then
5 rounds; each round runs every arm (order rotated per round) for 40 single calls and 10 chain32
runs. Samples: 200 single and 50 chain32 per arm per ctx.

# Hypothesis and falsifier

H1: M4 chain32 median < B0 chain32 median at every ctx >= 8192.
Falsified if M4 chain32 median >= B0 chain32 median at any ctx >= 8192.
B1 and single-mode results are reported without a hypothesis.

# Known limits stated up front

- M_gqa = 8 fills half of the kernel's 16-row tile; half the QK/PV MMA work is padding.
- MLX SDPA vector kernels and M4 run on different submission paths (MLX stream vs MTL4 queue).
- No result here licenses enabling the Split-KV path in the engine; that needs the real-tensor
  accuracy test (R2) and end-to-end measurement.

# Changelog

1.0.0 - 2026-11-29 - Frozen before the harness was written or any timing was taken.

# Amendment A1 — 2026-11-29: owner-directed battery run

Owner directive (2026-11-29, mains power outage): run the measurement now on battery to save battery
time. Everything above stays frozen. A run started with `RT_BENCH_OWNER_OVERRIDE=battery` skips the
environment gate, records the environment it ran in, and is labelled OWNER-OVERRIDE-EXPLORATORY. Such
a run does not decide H1 and is not admitted to final comparisons; H1 is decided only by a later run
that passes the gate. Method, shapes, arms, statistics and sanity gates are unchanged.
