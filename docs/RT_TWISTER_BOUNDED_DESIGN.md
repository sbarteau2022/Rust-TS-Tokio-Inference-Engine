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

None.
