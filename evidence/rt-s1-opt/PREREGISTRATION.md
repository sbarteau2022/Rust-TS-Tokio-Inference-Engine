# S1-opt preregistration (frontier campaign #1)

Frozen 2026-11-29 before any implementation cycle. Amendments are appended, dated, with new arm IDs.

## Hypotheses
- H1 (C1): hoisting the per-key address work (compile-time P, loop-invariant in-page term, 32-bit offsets, peeled new-token tail) lowers the S1K/B0 chain32 ratio at ctx 32768 from 2.2197 to <= 1.10, with S1K bitwise equal to B0.
- H2 (C2, only if H1 misses): prefetching block-table entries one TK group ahead closes the remaining gap.
- H3 (C3): a precompiled metallib lowers first-call latency of the S1 kernels versus JIT; scored by its own receipt, not the ratio gate.

## Arms
- B0: MLX fast SDPA on resident contiguous K/V (bench reference).
- S1K-base: commit b16d528 kernels (ratio 2.2197).
- S1K-C1, S1K-C2: candidate kernels per cycle.

## Metric and noise
Ratio = median S1K chain32 / median B0 chain32 over 3 rounds x 10 chains, quiet environment (AC power, 1-min load < 3, top process < 50%, A1 wait <= 600 s). The loop repeats the gate 3 times; a kept gain must beat the measured noise.
Bound: 67.1 MB K+V per step; ratio 1.10 => S1K <= 523.8 us (>= 128 GB/s); B0 = 141 GB/s.

## Falsifiers
- Any bitwise mismatch (bench exit 6, U-BIT fail, negative control not caught) rejects the cycle outright.
- H1 falsified if C1 moves the ratio by < 0.3.
- Two cycles without a kept gain: stop and report to the owner.

## Scope
```scope
{"allowed_paths": ["native/rt/rt_paged_sdpa.cpp", "native/rt/rt_paged_sdpa.h", "README.md", "docs/RT_S1_PAGED_DECODE_DESIGN.md"]}
```

## Gates
The owner's four gates apply unchanged (suite, ubit, eid, kernel <= 1.10 minimize, repeats 3). No extra gates.
```gates
[]
```

## Limits
Max 4 cycles, 2 hours. C3 needs build-system scope (build.rs); it will be added by a dated amendment if reached, not silently.
