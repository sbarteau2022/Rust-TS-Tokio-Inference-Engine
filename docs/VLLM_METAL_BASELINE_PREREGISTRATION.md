---
title: "Preregistration: vllm-metal frozen baseline arm B0"
document_type: "research"
version: "1.1.0"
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
