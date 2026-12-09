# Adversarial audit of the bounded twister run (b8a8d48), 2026-12-08

Independent auditor: a fresh-context agent (Sonnet), run at the owner's request. It worked in a
scratch worktree with Rust-only scratch tests, which are not committed and no longer exist. The
preregistered verdict (**NOT PASSED**) stands; this audit only interprets it. Numbers below are the
auditor's reported measurements; the scratch code is gone, so they are reproducible only by
re-running equivalent tests.

## Judgement

**The B4 failure is real for the test as preregistered, and it depends on load.** The passes
B1–B3 hold as defined, but are weaker evidence than they looked.

## 1. Correctness: sound

- The inverse is exact for non-unit keys: worst error 3.1e-16 over 5,000 cases.
- Known-answer readouts return cosine 1.000000000000 in both arms. A wrong age gives 0.7071, so the
  age convention is right and the readout depends on it.
- The B2 singular-value formula matches the full 256×256 step map to 5 digits at
  K = 0.2, 0.5, 0.707, 0.9 and 0.99.
- The GDN arm is correct.
- The readout decomposition sums to the true readout within 7e-16.

## 2. Statistics: the failure survives the uncertainty

- Ratio 0.8822.
- Trial bootstrap 95% CI [0.8744, 0.8899]; seed-cluster bootstrap CI [0.8743, 0.8907].
- Paired z = −4.5 against 0.9.
- Fresh seeds (1000–1063, 4,096 trials): 0.88225.

## 3. Confounds

- **Write placement (inside or outside the decay): rejected.** It is an exact global rescale, and
  the cosines agree to 16 digits.
- **Scoring against v rather than the stored error: not a confound.** The own-write signal is equal
  in both arms.
- **Load: confirmed.** The ratio passes at light load and fails at saturation.

| warm-up | b | ratio |
|---|---|---|
| 0 | [0.2, 0.99] | 0.977 |
| 8 | [0.2, 0.99] | 0.937 |
| 16 | [0.2, 0.99] | 0.916 |
| 32 | [0.2, 0.99] | 0.893 |
| 200 | [0.2, 0.99] | 0.882 |
| 200 | [0.05, 0.3] | 0.952 |
| 200 | [0.2, 0.6] | 0.915 |
| 200 | [0.5, 0.99] | 0.868 |

- **θ sweep (informational, not preregistered).** Ratio at the preregistered load: 10° 0.994,
  20° 0.979, 30° 0.953, 45° 0.882, 60° 0.786.

## 4. Mechanism: incomplete erase along the written key

The own-write signal is equal: 0.583 (twister) against 0.576 (GDN). The twister's loss is extra
noise power: 0.333 against 0.177. Of that 0.157 difference, 0.145 (about 92%) is old content left
along the target key.

After a write, old content u along the key becomes `(I − K Rᵀ)u`, with magnitude
`|e^{iθ} − K|·|u|`; GDN leaves `α(1 − K)u`. At K = 0.6 and θ = 45° that is about 0.72 against 0.39.

**B2's advantage and B4's loss are the same property.** The twister loses fewer bits per step
because it erases less.

## B1–B3

- **B1 holds by construction.** The step's linear part has operator norm (1 − ρ)·max(1, |e^{iθ} − K|)
  = 0.98 for all keys when K ≤ 1.41, and the numeric σ_max is 0.98000. GDN is bounded for the same
  reason. B1 shows boundedness, not superiority.
- **B2 is correct but narrow.** It is the other face of B4.
- **B3 is largely an artifact of the K range.** The ratio of median round-trip errors (twister
  against GDN) by b range:

| b range | ratio |
|---|---|
| [0.2, 0.99] | 1.2e7 |
| [0.2, 0.7] | 8.5 |
| [0.2, 0.5] | 1.1 |
| [0.05, 0.3] | 0.34 |

  The twister's advantage is exactness as K → 1, not invertibility in general. GDN's worst-case
  error is still only 4.1e-4.

## Suggested fair test (owner decides; any change is a dated amendment)

1. Make load a preregistered axis: warm-up 16, 64 and 200, and at least two b ranges.
2. Gate on the lower confidence bound of a paired bootstrap.
3. Add the decomposition arm, so a shortfall is attributed before it is read as "worse".
4. Sweep θ on fresh seeds (20°–45°) and choose θ by an explicit margin-for-recall trade-off.
5. Report B2 together with B4, and add an independent invertibility measure.
6. Use a B3 K range that favours neither arm, and report where GDN's error leaves machine precision.

Not verified: real model keys and values, a fitted linear decoder, the Metal path.
