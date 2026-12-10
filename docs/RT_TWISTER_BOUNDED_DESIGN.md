---
title: "Bounded twister: design and preregistration"
document_type: "design + preregistration"
version: "1.0.0"
date: "2026-12-08"
status: "PREREGISTERED. Frozen before any code for it was written or run. Changes only by dated amendment."
evidence_basis: "docs/RT_TWISTER_STABILITY_AB.md v1.0.0 + A1 + A2 (merged, PR #11); continuity d14s7, d15sr"
---

# 1. What changes and why

The §4.4 twister `S' = R(θ_t)[S + b(v − R(θ_t)ᵀ S k)kᵀ]`, with the golden phase as the per-step
rotation, grows without bound. The A/B showed the cause is per-step amplification, with net growth
wherever `Λ(θ) = E_K[½ ln(1 − 2K cos θ + K²)] > 0`. Harmonic resonance was refuted. A2 showed that
isotropic suppression subtracts exactly `−ln(1 − ρ)` from the growth rate.

The **bounded twister** applies both fixes:

    S' = (1 − ρ) · R(θ) [ S + b (v − R(θ)ᵀ S k) kᵀ ]

- **θ is a constant state-transport angle with Λ(θ) < 0**, not the golden phase. The golden phase
  stays on the address / T² factor (TPPE, `golden_step`); it is not a state operator.
- **ρ > 1 − e^{−λ₀}** is a homogeneous isotropic leak.
- **Exact per-step inverse** (twister status note §3, with the leak):
  `Y = R(θ)ᵀ S' / (1 − ρ)`; `z = (I − K R(θ)ᵀ)⁻¹ (Y k − K v)` with `K = b|k|²`;
  `S = Y − b (v − R(θ)ᵀ z) kᵀ`. The matrix `I − K Rᵀ` is block-diagonal 2×2 with
  `det = 1 − 2K cos θ + K² ≥ sin²θ`, so it is invertible for every K.

Forward iteration is forced: the inverse amplifies by `1/(1 − ρ)` per step. Each step stays exactly
invertible, with a conditioning bound that does not depend on K.

# 2. Frozen parameters

- d = 16; R(θ) = 8 identical 2×2 blocks; f64.
- **θ = 45°.** `Λ(45°) < 0` for every K in range, and the invertibility margin is sin 45° = 0.707.
- **ρ = 0.02.**
- **K = b|k|² ~ U[0.2, 0.99]**, unit keys. The range reaches toward 1 on purpose: there GDN's
  inverse degenerates (factor `1/(1 − K)`).
- **Comparison arm:** GDN `S' = α(S − b S k kᵀ) + b v kᵀ` with **α = 1 − ρ = 0.98** (matched decay).
- Seeds 201–208. Values v ~ N(0, 0.3²). Keys: random, coherent and ar09, as in the A/B.

# 3. Gates (frozen)

- **B0 inverse correctness (always-on).** Forward then inverse for one step recovers S to
  ≤ 1e-11 relative error, over 2,000 random (S, k, v, b) at θ = 45°, ρ = 0.02.
- **B1 bounded.** λ (as in the A/B, steps 2000–6000) is zero for all three key regimes, and
  ln‖S‖ stays in [−10, 10] for every seed.
- **B2 bits lost per step (twister claim F2).** Per-step bits lost = −log₂ of the smallest singular
  value of the step's linear map: twister `(1 − ρ)·min(1, |e^{iθ} − K|)`; GDN `α·(1 − K)`. Pass: the
  twister's median and 99th percentile over the K distribution are both strictly below GDN's.
- **B3 multi-step round trip (twister claim F1).** Run 64 steps forward from a random S₀, then
  invert 64 steps with the same (k, v, b) sequence. Report relative error ‖Ŝ₀ − S₀‖/‖S₀‖ per seed.
  Pass: the twister's median error is at least 10× smaller than GDN's.
- **B4 content retention (twister claim F4).** After a 200-step warm-up, write the next 8 steps and
  read each written key back at its age a = 1..8:
  - twister readout: `v̂ = R(θ)^{−a} S k / |k|²`;
  - GDN readout: `v̂ = S k / |k|²`.

  Score the cosine of v̂ to the written v, averaged over ages and 64 trials per seed. Pass: twister
  mean ≥ 0.9 × GDN mean (it may not be materially worse than what it replaces).
- **B5 cost (twister claim F3): deferred.** A CPU f64 reference does not measure the Metal kernel.
  It is reported (ns per step, twister / GDN) and not scored.

**Verdict.** The bounded twister is **COMPONENT-TESTED as a reference operator** if B0–B4 pass. Any
failure is reported as it stands, and a B4 failure means it is worse than GDN at retention.

# 4. Not claimed

No model-quality claim: by the twister status note §1, this is a different recurrence, and quality
needs training. No Metal-kernel claim. Real GDN captures (main Mac) are a separate, later run.

# 5. Amendments

## A1 (2026-12-08): fair retest after the adversarial audit

Preregistered before any A1 code was written or run. The v1.0.0 run stays recorded with its verdict
**NOT PASSED** (B4 0.882 against 0.9; `evidence/rt-twister-bounded/RESULTS.md`). A1 is a new test,
not a re-scoring of v1.0.0. It follows the audit (`evidence/rt-twister-bounded/AUDIT.md`), which
found:
- the B4 shortfall is real (95% CI about [0.874, 0.890]) and depends on load;
- 92% of it is old content left along the written key (an incomplete erase), which is the same
  property behind B2's pass;
- B1 holds by construction;
- B3's 1.2e7× advantage comes mostly from K near 1.

The audit's informational θ sweep (ratio 0.994 at 10°, 0.979 at 20°, 0.953 at 30°) motivated the
angles below. Those numbers came from the audit's seeds, so A1 uses fresh ones.

**Frozen A1 parameters.** d = 16; ρ = 0.02; GDN α = 0.98; unit random keys; v ~ N(0, 0.3²).
- θ ∈ {20°, 30°, 45°}.
- Load: warm-up W ∈ {16, 64, 200} steps.
- Write strength: R_lo with b ~ U[0.05, 0.5]; R_hi with b ~ U[0.2, 0.99].
- Fresh seeds 301–316 (16 seeds); 64 trials per seed per cell.

The retention procedure is as B4: warm-up, then 8 writes, read back at ages 1..8, twister readout
`R(θ)^{−a} S k`, cosine to v.

**Gates.**
- **A1-RET (retention, CI-bounded).** In each (θ, W, R) cell, the ratio is the twister's mean
  cosine over GDN's mean cosine across all trials and ages. Its lower bound L is the 2.5th percentile
  of a seed-cluster bootstrap: 10,000 resamples of the 16 seeds with replacement, splitmix64 seeded
  0xA1B0. A cell passes if L ≥ 0.9.
- **θ\* rule.** θ\* is the largest θ in {20°, 30°, 45°} that passes A1-RET in all six (W, R)
  cells. A larger θ is preferred because the invertibility margin sin θ is larger.
- **A1-INV (fair round trip).** At θ\*, run a 64-step round trip as B3 over R_lo, the range where
  neither arm degenerates. It passes if the twister's median relative error is ≤ 10× GDN's, i.e. not
  materially worse. The R_hi ratio is reported, not scored.
- **A1-B (always-on).** For θ ∈ {20°, 30°, 45°} and K ∈ [0.05, 0.99], the step's largest
  singular value is (1 − ρ)·max(1, |e^{iθ} − K|) = 1 − ρ, so the step is a contraction and B1
  holds by construction. Checked on a K grid against the formula.

**Reported, not scored.**
- Bits lost per step (median, p99) for each θ and range, stated together with retention as two
  faces of the same erase.
- Worst-case bits lost over K ∈ [0, 1): twister −log₂((1 − ρ) sin θ) (bounded); GDN unbounded.
- The decomposition at W = 200, R_hi for each θ: off-v power of the readout split into own write,
  old content along the target key, other old content, and later writes.

**Verdict.** The bounded twister **passes A1** if θ\* exists and A1-INV passes at θ\*. Otherwise the
result is reported as it stands: no tested angle keeps retention within 10% of GDN across load and
strength. Each cell is reported either way.

**Execution note.** The laptop is offline, so the first A1 run is a standalone `rustc --test` build
of std-only code (the same reference operator) in the cloud. Before merge, the in-crate
`cargo test` run must reproduce the same numbers bit for bit; the A1 code is deterministic.
