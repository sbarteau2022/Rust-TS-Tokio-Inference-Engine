---
title: "Preregistration: RoPE (A) vs TPPE (B) positional encoding in the rt engine"
document_type: "research"
version: "1.0.1"
date: "2026-11-18T09:05:00Z"
implementation_date: null
author: "Claude for Stewart Barteau"
reviewers: []
status: "complete"
related_files:
  - {path: "native/rt/rt_position.cpp", lines: null, role: "primary"}
  - {path: "native/rt/tests/test_rope_tppe_ab.cpp", lines: null, role: "test"}
related_issues: []
related_documents: ["RT_ABI_V2_DESIGN.md"]
tags: ["preregistration", "tppe", "rope", "ab"]
---

# Executive Summary

Owner request (2026-11-18): an A/B of RoPE and TPPE. Evidence ceiling: **COMPONENT-TESTED**. Both arms run in the engine's deterministic reference executor and CPU attention oracle. No arm is trained, so **no quality claim is possible or made**; a pretrained RoPE checkpoint run with TPPE would only measure damage. The real-model comparison remains the bakeoff in the hackathon repo's `TPPE-RADIUS-RULING.md` and needs an MLX executor first.

# Sources (verified this session)

TPPE spec `MasterDesignDocument/C06-Frontier-Push/TorodialPhasePositionalEncoder-Spec.md` (frozen recurrence); radial ruling `C12-Server-Inference-Engine/TPPE-RADIUS-RULING.md`; reference geometry `globalmind-runtime/src/tppe.rs`; positional key transform `PhyEngLastExam/harness/ablations/entries/ple-mistral/frontier/tppe_pages.py`. Prior result: `analysis/tpe_e2e/REPORT.md` (coherence-kernel e2e, MISS) — a different mechanism, not reused here.

# Arms (fixed before any run)

| ID | Positional transform on the rotary pairs of q and k |
|---|---|
| A | RoPE, HALF_SPLIT, theta 10000, angle_i(p) = p·theta^(−2i/rope_dims) |
| B | TPPE `multiscale_spiral_v3`: phases from the frozen recurrence θ_f ← θ_f + d_f + ω_f − k_f·sin ψ, θ_s ← θ_s + d_s + ω_s + k_s·sin ψ, ψ = θ_f − 2θ_s, from the origin, one step per position; ω_f 0.1, ω_s 0.05, k_f 0.3, k_s 0.15 (spec §2 freeze defaults); positional-only drives d_f = d_s = 0; angle_i(p) = phase(p)·base^(−⌊i/2⌋ / ⌈P/2⌉) with phase = θ_f for even i, θ_s for odd i, base 1e4, P = rope_dims/2 (tppe_pages.py); radial law `linear_log_v1` with u = 0 + 0.01·(0.35w + 0.65·ln(1+w)), w = (θ_f+θ_s)/2π, ρ = tanh(u/2) (tppe.rs test constants); rotated components scaled by 1 + 0.05·ρ (tppe_pages.py `radial_gain`). |

Same model, tokens, plans, pages, seeds and judge for both arms. B is rejected, never clamped, on a non-finite state, ρ rounding to 1, a nonpositive margin or a radius regression.

# Derived predictions (math before computation)

With d_f = d_s = 0, the lock offset δ = ω_f − 2ω_s = 0 and ψ(0) = 0, so sin ψ stays 0: θ_f(p) = 0.1p and θ_s(p) = 0.05p exactly (up to f64 summation error ≤ p·ε·θ ≈ 1.5e−6 rad at p = 262144). B's rotation is therefore relative (RoPE-like with a different frequency schedule); only the radial scale s(p) = 1 + 0.05·ρ(p) is not. For a score restricted to rotated dims, a common shift changes it by the factor s(p+Δ)s(p'+Δ)/(s(p)s(p')) ∈ (1, 1.1025), so the relative error is bounded by 10.25% and is > 0 whenever ρ advances.

# Hypotheses, metrics and falsifiers

| ID | Claim | Metric | Pass / falsifier |
|---|---|---|---|
| H1 | Both arms keep every engine invariant | determinism (repeat), batch invariance, chunked-prefill continuity, warm-prefix-cache = cold, GPU-independent (rotation precedes KV write) | any failure in either arm falsifies |
| H2 | A is translation invariant; B deviates only through the radial scale | max over cases of |q·k at (p+Δ, p'+Δ) − q·k at (p, p')| / (‖q‖·‖k‖), raw (pre-transform) norms, rope_dims = head_dim = 64, HALF_SPLIT; Δ ∈ {1, 17, 1000, 100000}; 256 random (q, k, p, p') with p, p' ≤ 160000 | A ≤ 1e−4 (f32 rotation of large angles); B in (0, 0.1025]; B = 0 or > 0.1025 falsifies the derivation |
| H3 | B's phases follow the derived linear law | max |θ_f(p) − 0.1p|, |θ_s(p) − 0.05p| for p ≤ 262144 | ≤ 1e−5 rad, else falsified |
| H4 | B stays inside its domain to Qwen3.6's 262144 positions | finiteness, ρ < 1, margin > 0, strict radius increase whenever w increases | first violation is recorded with its position; any violation ≤ 262144 fails H4 |
| H5 | Key relocation (re-rotating a stored k from p to p') equals direct encoding at p' for both arms | max abs error | ≤ 1e−4 relative. This shows only that the positional transform composes; in the toy executor K does not depend on its prefix, so it says nothing about cross-prefix K/V reuse in a real model |
| H6 | Encoding cost | ns per encoded head vector (CPU reference, median of 5) | reported, no threshold |

# What this cannot show

Model quality, perplexity, long-context behaviour of a trained model, or GPU speed. A TPPE win on any of those needs a TPPE-trained model or the real-trace bakeoff.

# Changelog

1.0.0 — 2026-11-18 — Written before implementation or any run; owner request.
1.0.1 — 2026-11-18 — Before any run: H2 normalization stated exactly (score change over raw ‖q‖·‖k‖, the quantity the 10.25% bound covers); no threshold changed.

# Results — 2026-11-18 (appended after the run; text above unchanged)

Run: `CXX=clang++ native/rt/tests/run_tests.sh test_rope_tppe_ab` (Apple M5 Pro, Apple clang, ASan+UBSan build) and `cargo test --features rt-engine --lib rt::scheduler::engine_gates` (Rust part of H1). Evidence label: **COMPONENT-TESTED**. 0 of 6 hypotheses falsified.

| ID | Measured | Verdict |
|---|---|---|
| H1 | Both arms deterministic, batch-invariant and chunk-continuous (C++ executor); warm prefix cache = cold solo run for attention-only and hybrid models and 6 concurrent requests = cold runs under arm B (Rust gates `ab_h1_*`); arm B changes outputs relative to A on the same inputs (not inert) | PASS |
| H2 | max |Δscore|/(‖q‖‖k‖): A 2.276e−08; B 9.328e−03 (min 3.850e−11) | PASS (B inside the derived (0, 0.1025]) |
| H3 | max |θ − linear law| for p ≤ 262144: 1.010e−07 rad; ψ identically 0 | PASS |
| H4 | finite, in-ball, strictly spiralling to p = 262144: w = 6258.2 turns, u = 21.9606, ρ = 0.999999999420, margin 5.803e−10 | PASS |
| H5 | relocation error / ‖k‖: A 2.934e−08, B 2.951e−08 | PASS |
| H6 | ns per 64-dim head, sanitizer build, median of 5: A 1289, B 2197 | reported |

**Reading.** With positional-only drives the frozen TPPE recurrence is exactly phase-locked, so arm B is a RoPE-like rotation with a different frequency schedule plus a position-dependent radial gain; the only departure from translation invariance is that gain, as derived. Arm B costs about 1.7× arm A on the CPU reference. Nothing here says which encoding a trained model would prefer.

**Exploratory observation (not preregistered).** At p = 262144 the Poincaré margin is 5.8e−10, far below f32 resolution (~6e−8 near 1). Any f32 implementation of ρ (for example a GPU kernel) would round ρ to 1 and, under TPPE-RADIUS-RULING.md, must reject rather than clamp, well before Qwen3.6's 262144-position window. The CPU path uses f64. A GPU TPPE path needs f64 radius, a log-domain margin, or a different radial budget; this is a new preregistration item, not a result.

**Not shown.** Model quality, perplexity, long-context behaviour of a trained model, GPU speed. The real-model comparison remains the bakeoff in `TPPE-RADIUS-RULING.md` and needs an MLX executor.

