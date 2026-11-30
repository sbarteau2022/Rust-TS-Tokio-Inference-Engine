# S1-opt (#1) certification — 2026-11-29

Label: **LIVE-MEASURED** (certified as the S1 baseline at owner instruction; the ≤1.10 kernel gate is at the boundary, not cleanly passed). The adversarial audit is **OPEN**: the owner may reopen #1 for systems-engineering work aimed at S1K faster than B0 (ratio < 1.00).

## Certified baseline
Commit `2386f52` (C1): compile-time power-of-two page size, hoisted lane base, 32-bit offsets when pool.size() <= 2^32-1, generic fallback. Bitwise equal to B0 (bench sanity), U-BIT 276/0 + negative controls, U-V 40/0, E-ID pass, suite pass (135 Rust, 8 native, MLX) on every cycle.

## Kernel ratio (S1K / B0 chain32, ctx 32768, Hq 16, Hkv 2, D 256, P 16, applegpu_g17s)
| Arm | samples | median | min-max | samples <= 1.10 |
|---|---|---|---|---|
| S1K-base (b16d528) | pre-campaign 2.2197; loop baseline 1.6477 / 1.5968 / 1.6147 | 1.6147 | 1.5968-1.6477 | 0 |
| C1 (certified) | 9 quiet parent runs, cycles 2-4 | 1.1119 | 1.0614-1.1179 | 2 |
| C2 (not admitted) | 7 quiet runs, cycles 2, 3 (first), 4 | 1.0985 | 1.0903-1.1112 | 4 |

Noise (A1, locked): 0.016. C2 − C1 median = −0.013, inside noise, so the loop correctly rejected C2 (cycles 2 and 4: no measured gain; cycle 3: interference outliers 1.4509 / 1.2967, see A2). C2 is kept in the failure ledger, not merged.

## Loop record
`frontier-loop/results.json` receipts: cycle 1 kept (3dead2bf004c), 2 rejected (6715a9f38e7c), 3 rejected (b43eaf6034cc), 4 rejected (522bd12a328d). Amendments A1 (noise re-measure) and A2 (quiet environment, strikes reset, one cycle) in `frontier-loop/AMENDMENTS.md`.

## Limitations
- Gate ≤ 1.10: C1 median 1.112 misses it by about 1%; stretch ≤ 1.00 not reached.
- GPU clock state moved B0 alone 298-517 us across the session; quiet() checks load and top process only.
- Precompiled metallib (C3) not attempted; needs build.rs scope by amendment.
- One shape, one device, batch size 1 (batched decode belongs to the hybrid continuous-batching campaign).
