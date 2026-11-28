---
title: "Preregistration: vllm-metal frozen baseline arm B0"
document_type: "research"
version: "1.2.0"
date: "2026-11-18T00:00:00Z"
implementation_date: null
author: "Claude for Stewart Barteau"
reviewers: ["Stewart Barteau (owner)"]
status: "approved"
related_files:
  - path: "fixtures/native-heldout.tsv"
    lines: null
    role: "test"
  - path: "fixtures/qwen-serving.json"
    lines: null
    role: "test"
  - path: "fixtures/qwen-serving-long.json"
    lines: null
    role: "test"
related_issues: []
related_documents: ["RUNTIME_SPLIT_DESIGN.md", "NATIVE_QWEN_GENERATION.md", "Failures.md"]
tags: ["preregistration", "baseline", "vllm-metal", "benchmark"]
---

# Executive Summary

Evidence label: **PROPOSED**. This fixes, before any run, how vllm-metal is measured as an external baseline (arm B0) against this repository's native engine (arm N0 today, N1 later). The owner approved this document on 2026-11-17 and it is now frozen. Changes are dated amendments with new arm IDs; this text is not edited. Note: the documentation standard asks for two reviewers before `approved`; only the owner has reviewed.

# Problem Statement

The engine's speed and quality claims have no external control. vllm-metal reports results on Qwen3.6-35B-A3B on Apple Silicon, the same family as the selected checkpoint, so it can serve as that control if the comparison is matched.

# Arms

| ID | Engine | Settings |
|---|---|---|
| B0a | vllm-metal | prefix caching off, no speculative decoding |
| B0b | vllm-metal | prefix caching on, no speculative decoding |
| N0 | current native engine (`rs_qwen_*`) | MTP off, regular KV |
| N0m | current native engine | MTP on; reported separately, never compared to B0 as like-for-like |

vllm-metal's MTP supports only Gemma 4, so no B0 arm uses speculative decoding.

# Matched Conditions

- Same machine: Apple M5 Pro, 48 GiB unified memory, macOS 27.0.1 (read 2026-11-17). Power source and Low Power Mode off are recorded per run; no other GPU load; one engine running at a time.
- Same model bytes: Combined identity `509cc92543203798f2db08b6fb6cbb38a80942fc0437ae81a3ef9ff27720915b`. Both engines must load these exact bytes.
- Same chat template (SHA-256 `55d4931433fe502b794226ee7f4d206a6bdd436ac9f80eb7d8ebb4c639f9ea0c`), single-turn, thinking disabled.
- Greedy decoding (temperature 0), max output tokens 4096 for every prompt in both engines, same stop/EOS handling.
- Prompt sets: `fixtures/qwen-serving.json`, `fixtures/qwen-serving-long.json`, and `fixtures/native-heldout.tsv` (quality only). Fixture SHA-256 values are recorded before the first run.
- Versions recorded: vllm, vllm-metal, mlx, mlx_lm, this repository's commit.
- vllm-metal `--gpu-memory-utilization 0.80`; N0 given an equivalent memory budget (0.80 of unified memory available to the GPU, recorded per run).
- vllm-metal is installed on the Mac and has served a Gemma MLX model; loading the Combined bytes is the first, still-unrun check. The Python environment it is installed in is recorded at run time.

# Metrics

At concurrency 1, 2, 4, 8 and 16: TTFT p50/p95, inter-token latency p50/p95, aggregate output tokens/s, completed-request fraction, peak process memory and peak Metal allocation. Separately: held-out strict score per arm.

# Procedure

One warm-up pass per arm per concurrency, discarded. Then three repetitions. Every run, including crashes and timeouts, is recorded; failures go to `Failures.md` and are never deleted.

# Admission and Decision Rules

- A run is admitted to the comparison only if every request completes with EOS or max tokens and no engine error.
- "Arm X is faster at concurrency c" may be claimed only if all three admitted repetitions of X beat all three of the other arm on that metric.
- Throughput claims never override quality: held-out scores are reported next to every speed result.

# Falsifiers and Known Risks

- If vllm-metal cannot load the Combined bytes unmodified, B0 is recorded as failed. Any substitute checkpoint requires a dated amendment with new arm IDs and must be run in both engines; no silent substitution.
- If N0 cannot run a concurrency level, that cell is recorded as failed, not omitted.
- B0b vs N0 is not like-for-like if N0 has no prefix reuse; it is reported, labeled, and excluded from headline comparisons.

# Testing Evidence

None yet.

# Next Stage

After owner approval: install vllm-metal on the Mac, run the load check on the Combined bytes, then the protocol above. Outputs go under `evidence/vllm-metal-baseline/`.

# Changelog

1.0.0 — 2026-11-18 — Drafted for owner review; not frozen.
1.1.0 — 2026-11-18 — Owner approval: GPU memory utilization 0.80, max output tokens 4096, hardware recorded. Frozen before any B0 run.

# Amendment A1 — 2026-11-18: target model changed to Qwen3.6Cyber

Owner decision (2026-11-18): run the baseline on `~/Desktop/Qwen3.6Cyber`. Everything above stays frozen as written; this amendment adds arms and records why the original arms did not run.

**Original arms not run.** B0a, B0b, N0 and N0m require the Combined bytes (identity `509cc925…`). The recorded path `~/models/fused/Qwen3.6-MoE-Combined` no longer exists and a Spotlight search on 2026-11-18 found no copy. Per the falsifier clause, B0 is recorded as failed (checkpoint unavailable); no result is substituted.

**New arms.**

| ID | Engine | Settings |
|---|---|---|
| B1a | vllm-metal | prefix caching off, no speculative decoding |
| B1b | vllm-metal | prefix caching on, no speculative decoding |
| N0c | current native engine (`rs_qwen_*`) | MTP off, regular KV |
| N0cm | current native engine | MTP on (sidecar `model-mtp.safetensors`); reported separately, never compared to B1 as like-for-like |

**Model identity.** `/Users/stewartbarteau/Desktop/Qwen3.6Cyber`, base weights only (the `adapters/` directory is not loaded). Content identity `87d51dbd23140ea307901512023dc5de0636dbf312bc0b087b245aae78c63a5f` from `serving::weights::Manifest::read` (20,000,101,760 payload bytes; hashed 2026-11-18 in 33.4 s). That identity covers every regular file in the directory, including `README.md`, `design.md` and `serve.sh`, so any edit there changes it: each run re-hashes and must match. Architecture `qwen3_5_moe` (40 layers, 10 full attention, 30 gated-delta, 256 experts), 4-bit affine group 64 with 8-bit expert gates. Chat template SHA-256 `55d4931433fe502b794226ee7f4d206a6bdd436ac9f80eb7d8ebb4c639f9ea0c`, identical to the frozen value.

**Software.** vllm 0.33.0, vllm-metal 0.33.0, mlx 0.32.4, mlx-lm 0.32.3.dev12 (Homebrew `/opt/homebrew/bin/vllm`). The native engine uses the same MLX 0.32.4. The protocol cites the v0.28 release notes; results are attributed to 0.33.0 only.

**Unchanged.** `--gpu-memory-utilization 0.80`, max output tokens 4096, greedy decoding, the prompt fixtures, concurrency 1/2/4/8/16, warm-up plus three repetitions, admission and decision rules, failure recording.

**Added risks.**
- N0's existing quality evidence (held-out 15/16, continuation bounds) was measured on Combined, not on this checkpoint. N0c quality is measured in this run; nothing is inherited.
- If vllm-metal 0.33.0 does not accept `--gpu-memory-utilization`, B1a/B1b fail as specified; no substitute setting without a further amendment.
- `fixtures/native-model.path` still names Combined and is left unchanged as historical evidence; N0c passes the Cyber path explicitly.

1.2.0 — 2026-11-18 — Amendment A1 (owner decision): arms B1a, B1b, N0c, N0cm on Qwen3.6Cyber; B0 recorded as not run.

