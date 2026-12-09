---
title: "Twister stability A/B: harmonic resonance versus per-step amplification"
document_type: "design + preregistration"
version: "1.0.0"
date: "2026-12-08"
status: "PREREGISTERED. Frozen before any code for this A/B was written or run. Changes only by dated amendment."
related: "Project doc claude/twister-stability-band-2026-12-08.md (scratch lead); twister §4.4 update"
---

# 1. Question

Under the twister update (§4.4)

    S' = R(θ_t) [ S + b (v − R(θ_t)ᵀ S k) kᵀ ]

the state norm grows under golden-angle schedules (scratch: ‖S‖ ≈ 1e33 after 10k steps). Two
explanations compete:

- **H-R (owner):** the lift is amplitude accumulated over the rotation period through harmonic
  resonance, i.e. it needs phase coherence of the rotation sequence across steps.
- **H-P:** the lift is per-step amplification. Along k the step has gain `|e^{iθ} − K|`,
  `K = b|k|²`, which exceeds 1 exactly when `cos θ < K/2`. It needs no coherence across steps.

The A/B decides between them with preregistered rules. Label of any outcome: COMPONENT-TESTED on
synthetic inputs only (real GDN captures are not available on this machine; see section 7).

# 2. Fixed setup

- Dimension d = 16. R(θ) = 8 identical 2×2 rotation blocks. f64 throughout.
- Per step: key k unit-norm; value v ~ N(0, 0.3²) per component; b = b_scale · U[0.2, 0.8]
  (so K ∈ [0.2, 0.8]·b_scale, K_max/2 = 0.4 at b_scale = 1, band edge θ* = arccos 0.4 = 66.42°).
- State starts at 0. Steps 1..6000. Norm renormalised whenever it leaves [1e-100, 1e100], with the
  log factor carried exactly, so growth rates are exact through overflow.
- RNG: splitmix64, seeds 1..8 per arm. Keys, values and b use one stream; shuffles use another.

# 3. Metric

λ = (ln‖S_6000‖_F − ln‖S_2000‖_F) / 4000, per seed. Report mean and standard error (SE) over
8 seeds. "Zero" means |mean λ| ≤ 3·SE + 1e-5.

# 4. Arms

Key regimes, applied to every schedule:
- `random`: i.i.d. uniform unit keys.
- `coherent`: one fixed key for all steps.
- `ar09`: correlated keys, k_t = normalise(0.9·k_{t−1} + 0.436·ξ_t), ξ_t i.i.d. normal (models the
  correlation of real text keys).

Schedules (each run **ordered** and **shuffled**; shuffled = a seeded uniform permutation of the
same 6000 angles, so the multiset of angles is identical and only the order changes):
- `golden`: θ_t = 2π·frac(tφ).
- `cyc_out`: period-3 cycle (30°, 75°, 120°); two of three angles are outside the band.
- `cyc_in`: period-3 cycle (15°, 30°, 45°); all inside the band.
- `cyc8_in`: period-8 cycle (45°, 45°, …) with alternating sign (+45°, −45°); inside the band.

Band sweep (ordered only, `random` and `coherent` keys): fixed θ ∈ {60°, 64°, 66°, 68°, 70°, 75°}.

# 5. Decision rules (frozen)

- **D1 shuffle invariance.** For `golden` and `cyc_out` under each key regime:
  - invariant if |λ_ord − λ_shuf| ≤ max(3·SE_diff, 0.10·|λ_ord|), with SE_diff = √(SE_ord² + SE_shuf²);
  - **collapses** if λ_shuf < 0.5·λ_ord and λ_ord is not zero.
  H-P predicts invariant everywhere. H-R predicts collapse.
- **D2 band null.** For `cyc_in` and `cyc8_in`, ordered, every key regime including `coherent`:
  H-P predicts λ zero (no lift inside the band even at an exact period with a coherent key).
  H-R predicts λ > 0 (exact periodicity plus coherence is maximal resonance).
- **D3 band edge.** In the sweep, H-P predicts λ zero for θ ≤ 66° and λ > 0 (not zero) for
  θ ≥ 70°, in both key regimes. 68° is reported, not scored.
- **D4 lemma (always-on unit test).** For random S, k, θ, b, the k-direction gain of the linear
  part equals |e^{iθ} − K| to 1e-12 relative. This checks the algebra, not the hypotheses.

**Verdict.** H-P is supported if D1 is invariant in every case, D2 is zero in every case, and D3
holds. H-R is supported if D1 collapses in at least one outside-band case **and** D2 gives λ > 0 in
at least one case. Any other combination is reported as **mixed**, with each rule's outcome. The
test computes and prints the verdict; it asserts nothing about which hypothesis wins.

Reported, not scored: λ ratio coherent / random outside the band (the size of the coherence
effect that H-R's intuition points at).

# 6. Falsifiers stated in advance

- If shuffling collapses the lift outside the band, H-P is false as a sole cause.
- If any inside-band arm grows, the band claim is false.
- If the lemma test fails, the analysis behind H-P is wrong and the A/B is void.

# 7. Limits

Synthetic keys and values; d = 16; f64; one update rule (§4.4 as written). No claim about real GDN
captures or model quality. Real-capture replication needs `scripts/bench/gdn_reversibility.sh
capture` on the main Mac and is a separate run.

# 8. Amendments

**A1 (2026-12-08, before any A/B code was written).** Label error in section 4: arm `cyc8_in`
alternates +45° and −45°, which is period 2, not period 8. The arm runs exactly as described (the
alternating ±45° sequence), keeps its name for traceability, and stays under D2 unchanged. No rule,
threshold or arm is otherwise changed.

**A2 (2026-12-08, preregistered before the A2 code was written or run).** Owner framing (continuity
`d13ck`): under homogeneous isotropic suppression, forward iteration is forced and the harmonic
lift fluctuates within an optimal band without collapsing. The rules below were drafted after a
scratch run (`/tmp/tw/leak.rs`) showed the pattern, so A2 uses **fresh seeds 101–108** and **new
angle and ρ values** that the scratch run did not use. The v1.0.0 rules and verdict are unchanged.

Suppression: after each §4.4 step, `S ← (1 − ρ) S` (a scalar on the whole state). ρ = 0 reproduces
v1.0.0 bit for bit; the A1 report is rerun unchanged as a check.

Definitions:
- `Λ(θ) = E_K[½ ln(1 − 2K cos θ + K²)]` with K ~ U[0.2, 0.8], computed by 10,000-point midpoint
  quadrature. It is the mean log gain along a fixed key.
- "zero" as in section 3.

Rules:
- **P1 leak law.** Arms: golden/random, golden-increment 137.5°/random, 72°/coherent, cyc_out/ar09.
  ρ ∈ {0.003, 0.007, 0.015, 0.03, 0.06}. λ₀ is measured on the same seeds with ρ = 0. Prediction:
  `λ_ρ = max(0, λ₀ + ln(1 − ρ))`. Scored only where |λ₀ + ln(1 − ρ)| > 0.002, i.e. away from the
  transition. Pass: |λ_ρ − pred| ≤ max(3·SE, 0.10·pred) + 2e-5 when pred > 0; λ_ρ zero when
  pred = 0.
- **P2 bounded and alive.** ρ = 0.02; fixed angles {10°, 25°, 40°, 55°, 65°}; keys random,
  coherent, ar09. Pass: λ zero, and for every seed ln‖S‖ stays inside [−10, +10] over steps
  2000–6000 (never diverges, never decays toward zero).
- **P3 amplitude rises toward the edge.** Same arms as P2, coherent keys. With
  m(θ) = median ln‖S‖ over steps 2000–6000, averaged over seeds, the prediction is that m is
  strictly increasing over 10° < 25° < 40° < 55° < 65°.
- **P4 refined edge (no suppression).** Coherent key; fixed θ ∈ {71°, 72°, 73°, 74°, 77°}.
  Prediction: `λ ≈ max(0, Λ(θ))`. Scored only where |Λ| > 0.002. Pass: λ zero when Λ < −0.002;
  when Λ > 0.002, λ not zero and |λ − Λ| ≤ 0.25·Λ + 3·SE. Random keys are reported, not scored.

Verdict: the owner framing is **SUPPORTED in the conditional form** (suppression beats λ₀ and the
rotation stays in the band) if P1, P2 and P3 pass. P4 is scored separately as the refined edge
criterion. Any failure is reported as it stands.
