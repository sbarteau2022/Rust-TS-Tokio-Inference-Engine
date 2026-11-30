# S1-opt preregistration amendments

## A1 (2026-11-29, owner-approved): re-measure kernel-gate noise
Reason: the loop's noise (kernel 0.1749) was measured once, on the first baseline, while the machine was still settling (B0 alone swung 328-517 us between runs). Cycle 2 later measured a spread of 0.016 on the parent and 0.003 on the candidate. A 0.175 threshold near ratio 1.10 would require S1K to beat contiguous B0, so no cycle can be admitted.
Change: the stored noise is discarded and re-measured once by the harness (core.measure_noise: max-min of the gate's 3 repeats) at the start of cycle 3, with bird/fileproviderd frozen and the quiet() guard active. The re-measured value is then locked for the rest of #1. Gates, thresholds (ratio <= 1.10), repeats and the bench are unchanged. Arm: S1K-C2r (C2 code, re-submitted).
Falsifier: if the re-measured noise is >= 0.05, the machine is not quiet enough to admit sub-0.05 gains and #1 stops for an owner report.

## A2 (2026-11-29, owner-approved): quiet environment, strikes reset, one fresh C2 cycle
Reason: cycle 3 candidate samples 1.0903 / 1.4509 / 1.2967 against six earlier C2 samples in 1.0951-1.1056; during the run launchd (15% CPU, respawn churn from the 30 s freeze agent) and a local surreal-db (10%) were active, neither present in cycles 1-2.
Change (environment only; gates, bench, thresholds, noise 0.016 unchanged): freeze agent interval 30 s -> 300 s; surreal-db SIGSTOPped for the cycle and resumed after; strikes reset via `loop.py resume`. Arm S1K-C2r2 = C2 code unchanged. One cycle only.
Certification (owner instruction): on a kept C2, #1 is certified as the S1 baseline. The adversarial audit stays OPEN: the owner may reopen #1 for systems-engineering work aimed at S1K faster than B0 (ratio < 1.00).
