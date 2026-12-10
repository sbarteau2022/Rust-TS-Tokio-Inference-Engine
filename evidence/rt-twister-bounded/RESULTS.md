# Bounded twister: results (2026-12-08)

Preregistration: `docs/RT_TWISTER_BOUNDED_DESIGN.md` v1.0.0 (commit `a2aa0fb`, before code). Code:
`src/rt/twister.rs` (reference operator) and `src/rt/twister/tests.rs`. Run:
`cargo test --release twister_bounded_report -- --ignored --nocapture` on macOS arm64,
rustc 1.100.1. Raw output: `RESULTS_RAW.txt`. Synthetic inputs, d = 16, f64.

## Verdict: NOT PASSED as preregistered (B4 retention failed)

| gate | outcome | numbers |
|---|---|---|
| B0 exact inverse (always-on) | **pass** | one-step round trip ≤ 1e-11 over 2,000 random cases; ρ = 1 refused |
| B1 bounded | **pass** | λ zero (random +0.000008, coherent +0.000039, ar09 +0.000007); ln‖S‖ ∈ [−1.13, +1.43] |
| B2 bits lost per step | **pass** | twister median 0.475, p99 0.529; GDN median 1.331, p99 5.838 |
| B3 64-step round trip | **pass** | median relative error: twister 2.74e-15, GDN 3.57e-8 (1.3e7×) |
| B4 retention ≥ 0.9 × GDN | **FAIL** | mean cosine: twister 0.6535, GDN 0.7407, ratio **0.882** |
| B5 cost (reported) | not scored | CPU f64: twister 120 ns/step, GDN 72 ns/step (1.66×) |

Retention by age (twister / GDN): 1: 0.735 / 0.859 · 2: 0.709 / 0.813 · 3: 0.703 / 0.789 ·
4: 0.658 / 0.749 · 5: 0.652 / 0.726 · 6: 0.618 / 0.697 · 7: 0.587 / 0.654 · 8: 0.566 / 0.638.

## Reading

- **What the twister was built for holds.** It is bounded. Each step is exactly invertible with a
  conditioning floor that does not depend on K. It loses 0.48 bits per step against GDN's 1.33 (p99
  0.53 against 5.84), and 64 steps reverse to 1e-15.
- **The price is recall.** It retrieves stored values about 12% worse than GDN at matched decay, and
  worst at age 1. Likely mechanism (not yet tested): the erase compares the prediction in a rotated
  frame against the unrotated state, adding cross-talk that GDN, erasing in one frame, avoids.
- **Not done here:** tuning θ to trade margin (sin θ) for recall. That needs a dated amendment with
  fresh seeds; this run stays recorded as a failure.

## Limits

Synthetic keys and values, d = 16, f64, CPU reference. No Metal kernel, no real GDN captures, no
model-quality claim.

# Amendment A1: fair retest after the audit (2026-12-08)

Preregistered at `b393e3f` before the A1 code. Code: `src/rt/twister/a1_tests.rs`. Run:
`cargo test --release twister_a1_report -- --ignored --nocapture`, 1.6 s, in-crate on macOS arm64,
rustc 1.100.1. Raw output: `A1_RAW.txt`. Fresh seeds 301–316, 64 trials per seed per cell.

## Verdict: A1 PASS (θ\* = 30°, invertibility margin sin θ\* = 0.5)

The v1.0.0 verdict (θ = 45°) stays **NOT PASSED**. A1 is a new test of the angle choice.

### A1-RET (retention ratio twister/GDN; lower bound = 2.5th percentile of a seed-cluster bootstrap)

| θ | R_lo W16 | R_lo W64 | R_lo W200 | R_hi W16 | R_hi W64 | R_hi W200 |
|---|---|---|---|---|---|---|
| 20° | 0.990 (0.986) | 0.986 (0.980) | 0.987 (0.980) | 0.983 (0.979) | 0.979 (0.974) | 0.977 (0.972) |
| **30°** | 0.980 (0.973) | 0.974 (0.965) | 0.965 (0.959) | 0.960 (0.955) | 0.953 (0.946) | 0.945 (**0.941**) |
| 45° | 0.958 (0.953) | 0.942 (0.936) | 0.933 (0.926) | 0.915 (0.911) | **0.891 (0.886) FAIL** | **0.883 (0.877) FAIL** |

The 45° R_hi W200 cell reproduces the v1.0.0 failure on fresh seeds (0.8827 against 0.882).

### A1-INV (64-step round trip at θ\* = 30°)

| range | twister median | GDN median | result |
|---|---|---|---|
| R_lo (scored) | 2.35e-15 | 1.30e-15 | ratio 1.81, **pass** (not materially worse) |
| R_hi (reported) | 1.25e-14 | 1.78e-8 | |

### A1-B (always-on)

The numeric σ_max of the 256×256 step map equals 1 − ρ for θ ∈ {20°, 30°, 45°} and K up to 0.99.
The step is a contraction by construction.

### Reported, not scored

**Bits lost per step**, median / p99 for each arm, and the twister's worst case over K ∈ [0, 1):

| θ | twister R_lo | GDN R_lo | twister R_hi | GDN R_hi | twister worst case |
|---|---|---|---|---|---|
| 20° | 0.447 / 0.864 | 0.491 / 1.016 | 1.072 / 1.577 | 1.334 / 5.832 | 1.577 |
| 30° | 0.399 / 0.714 | 0.493 / 1.016 | 0.844 / 1.029 | 1.337 / 5.789 | 1.029 |
| 45° | 0.301 / 0.467 | 0.495 / 1.017 | 0.475 / 0.529 | 1.332 / 5.796 | 0.529 |

GDN's worst case is unbounded as K → 1.

**Decomposition** at W = 200, R_hi: off-v power of old content left along the target key, twister
against GDN. 20°: 0.138 against 0.115. 30°: 0.173 against 0.115. 45°: 0.252 against 0.115. A
smaller θ narrows the incomplete-erase gap, as the audit predicted. The decomposition sums to the
readout within 1e-9 (asserted).

## What A1 establishes (synthetic, COMPONENT-TESTED)

At **θ = 30°, ρ = 0.02** the bounded twister:
- keeps retention within 6% of GDN (CI lower bound ≥ 0.941) across light to saturated load and weak
  to strong writes;
- matches GDN's round-trip exactness where GDN is well conditioned, and stays exact where GDN
  degenerates;
- loses at most 1.03 bits per step for any K (GDN: unbounded);
- is a contraction by construction.

The margin-for-recall trade-off is now explicit: 20° buys about 3% more recall for a margin of 0.34;
45° buys a margin of 0.71 and fails at saturation.

## Limits

Synthetic keys and values, d = 16, f64, CPU reference. No Metal kernel, no real GDN captures, no
model-quality claim.
