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
