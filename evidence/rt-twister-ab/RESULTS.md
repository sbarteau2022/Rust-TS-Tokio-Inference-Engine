# Twister stability A/B: results (2026-12-08)

Preregistration: `docs/RT_TWISTER_STABILITY_AB.md` v1.0.0 (commit `53ec224`) and Amendment A1
(`0f84882`, a label fix), both committed before the code. Code: `src/rt/twister_ab.rs`. Run:
`cargo test --release twister_ab_report -- --ignored --nocapture` on macOS arm64, rustc 1.100.1,
22.9 s. Raw output: `RESULTS_RAW.txt`. Label: **COMPONENT-TESTED, synthetic inputs only.**

## Verdict under the frozen rules: MIXED

| rule | outcome |
|---|---|
| D4 lemma (always-on) | **pass** 2/2: gain along k = \|e^{iθ} − K\| to 1e-12; off-k gain exactly 1 |
| D1 shuffle invariance | **not all invariant, no collapse** |
| D2 band null | **pass** in all 6 cases |
| D3 band edge | **fail** at 70° |

### D1 (λ per step, mean ± SE over 8 seeds)

| schedule | keys | ordered | shuffled | rule |
|---|---|---|---|---|
| golden | random | +0.00752 ± 0.00009 | +0.00745 ± 0.00011 | invariant |
| golden | coherent | +0.00069 ± 0.00080 (zero) | +0.00277 ± 0.00135 (zero) | invariant |
| golden | ar09 | +0.00615 ± 0.00013 | +0.00797 ± 0.00010 | neither (shuffle **raises** λ) |
| cyc_out | random | +0.00161 ± 0.00009 | +0.00155 ± 0.00010 | invariant |
| cyc_out | coherent | −0.00008 (zero) | −0.00009 (zero) | invariant |
| cyc_out | ar09 | +0.00067 ± 0.00010 | +0.00160 ± 0.00014 | neither (shuffle **raises** λ) |

### D2 (inside the band, ordered)

All six arms are zero, including an exact period with a fully coherent key: cyc_in at −0.00002 ±
0.00004, cyc8_in at +0.00003 ± 0.00003.

### D3 (fixed angle)

- Zero at 60°, 64° and 66°, as predicted.
- Zero at 70° in both key regimes. The prediction was growth, so **D3 fails**.
- Growth at 75°: +0.00066 (random), +0.00912 (coherent).

### Reported, not scored

Coherence ratio at 75° fixed: coherent/random = 13.75. Under the golden schedule: 0.09.

## What the math decided

1. **Harmonic resonance (H-R) as the cause is refuted.** Both of its distinguishing predictions
   failed. There is no lift inside the band at maximal periodicity and coherence (D2). Shuffling
   never collapsed the lift (D1); for correlated keys it *increased* it.
2. **Per-step amplification (H-P) is necessary but not sufficient as stated.** Nothing grows where
   no step can amplify (D2, D3 at ≤ 66°). Two of its claims failed:
   - Order matters for correlated keys. The golden ordering *suppresses* growth by 23% (golden)
     and 58% (cyc_out) relative to the same angles shuffled. That fits golden rotation as
     anti-resonant (KAM), not resonant.
   - Net growth starts later than per-step amplification becomes possible: none at 70°.

## Post-hoc explanations (NOT evidence; need Amendment A2 on fresh arms)

- **Edge.** Per-step amplification is possible from arccos(K_max/2) = 66.4°, but net growth needs
  the average log gain `E_K[ln|e^{iθ} − K|]` to be positive. A hand estimate over K ~ U[0.2, 0.8]
  is negative at 70° and positive at 75°. That predicts the net edge between 70° and 75°.
- **Ordering.** Under correlated keys, successive golden rotations spread consecutive
  amplifications across different phases, so they partly cancel; a random order loses that.

Both are post-hoc and need preregistered tests on new angles (71°–74°) and fresh seeds.

## Limits

Synthetic keys and values, d = 16, f64, §4.4 as written. No real GDN captures (lost; recapture on
the main Mac). No claim about model quality.

# Amendment A2: homogeneous isotropic suppression (2026-12-08)

Preregistered at `bf7198c`, before the A2 code. Fresh seeds 101–108, and angle and ρ values not
used in the scratch run. Raw output: `RESULTS_A2_RAW.txt`.
Run: `cargo test --release twister_ab_a2_report -- --ignored --nocapture`, 2.2 s.
Integrity checks: the always-on test `a2_rho_zero_reproduces_v1_bitwise` passes, and the v1 report
rerun is byte-identical apart from timing.

## Verdict: owner framing SUPPORTED in its conditional form; refined edge criterion SUPPORTED

| rule | outcome | key numbers |
|---|---|---|
| P1 leak law `λ_ρ = max(0, λ₀ + ln(1 − ρ))` | **pass** (every scored case) | golden-inc ρ = 0.015: 0.01442 vs 0.01442; golden ρ = 0.003: 0.00491 vs 0.00491 |
| P2 bounded and alive, ρ = 0.02 | **pass** 15/15 | λ zero in every arm; ln‖S‖ ∈ [−1.45, +1.30] over all seeds |
| P3 amplitude rises toward the edge | **pass** | m = −0.358, −0.299, −0.177, +0.054, +0.355 (10°→65°) |
| P4 `λ ≈ max(0, Λ(θ))`, coherent key | **pass** | 77°: Λ +0.02467, λ +0.02471; 71–73°: Λ < 0, λ zero; 74° Λ +0.00056, not scored, λ +0.00066 |

**Weakness, stated:** the P1 arm 72°/coherent never grew (λ₀ zero), so it tested the leak law only
trivially. P4 explains why: Λ(72°) = −0.016 < 0. The other three P1 arms carry the test.

## What this establishes (synthetic, COMPONENT-TESTED)

1. **Isotropic suppression subtracts exactly −ln(1 − ρ) from the growth rate.** The twister is
   bounded if and only if ρ > 1 − e^{−λ₀}, to measurement precision.
2. **When it is bounded, it is alive.** The state fluctuates in a finite range, never diverging and
   never collapsing to zero. That is a damped, driven resonator.
3. **Sustained amplitude peaks just inside the edge,** which is the owner's "optimal band".
4. **The edge of net growth is where the mean log gain `Λ(θ)` crosses zero** (≈ 73.9° for
   K ~ U[0.2, 0.8]). It is not where a single step can first amplify (66.4°). For a fixed key
   direction, Λ predicts the growth rate quantitatively.
5. **Cost:** with ρ > 0, backward iteration amplifies by (1 − ρ)^{−1} per step. Each step stays
   invertible, but long-horizon reversibility is lost, so forward iteration is forced.

Limits as in v1: synthetic inputs, d = 16, f64. Real GDN captures still need the main Mac.
