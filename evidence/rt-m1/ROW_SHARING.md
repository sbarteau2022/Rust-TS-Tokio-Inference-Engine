# M1 cycle 1: row-sharing kernels (paged attention rows, quantized matmul rows)

Evidence label: **LIVE-MEASURED** (Apple M5 Pro, arch applegpu_g17s, 2026-11-30, MLX 0.32.5 vendored). Kernels and probe coverage only; nothing is wired into the engine.

## Verdicts

| Gate | Result | Numbers |
|---|---|---|
| A1 correctness (paged_sdpa_rows) | **PASS** | row r bitwise equal to the existing M=1 `paged_sdpa`, every M in 1..32, N in {1024, 8192, 32768}, D=256; D=128 at N=1024 (D=128 at N>=8192 is MLX's unported `_gqa` 2-pass: unsupported, as in S1) |
| A2 cost (t(M=8) <= 1.5 x t(M=1), N=32768) | **FAIL** | t(1)=333 us, t(8)=2361 us = 7.08x (grouped today: 2391 us). Target was <= ~455 us |
| FALSIFIER A (>2.5x with KV read once) | **TRIGGERED** | see "What is binding" |
| B1 correctness (qmv_rows) | **PASS** | bitwise equal to M=1 `quantized_matmul`, every M in 1..32, at lm_head 248320x2048, 2048x2048, 512x2048, K=512 N=2048 |
| B2 cost (t(M=8) <= 1.3 x MLX M-row call) | **FAIL** | lm_head 3625 us vs 820 us = 4.42x; 2048x2048 37.4 vs 16.7 us = 2.24x; 512x2048 1.74x; K=512 1.09x (pass, 20 us op) |
| FALSIFIER B (> 2x on lm_head) | **TRIGGERED** | 4.42x. Better than M x M=1 repeat (5423 us, 6.6x) by only 1.5x |
| U-BIT / suite | green | `s1opt_gates.sh suite` PASS (168 cargo, 8 native, MLX executor), `ubit` PASS (276 pass, 0 fail, negative controls ok) |

The invariance half of the idea is confirmed and is now a kernel that exists. The cost half is not: the premise "the cost is the KV (or weight) read" is measured to be false on this hardware for these two ops.

## Design note: why fixed `blocks` gives invariance

paged_sdpa_rows is the S1 2-pass kernel (sdpa_vector_2pass_1 / _2 ported from MLX, KV addressed through the block table) with the query-row axis opened up. For a row, the result is a function of: the sequence of keys visited by each split (`block_idx, block_idx + blocks, ...`, in order), the per-key online-softmax update, the per-split partials (stored bf16), and the stage-2 reduction over `blocks` partials. TK only batches loads; it does not change the order. Masked keys leave the running state untouched.

Therefore a row's bits depend on N (through `blocks`) and its own query, and on nothing else. `paged_sdpa_rows` takes `blocks` from `paged_sdpa_select(arch, ctx + 1, ..., L = 1)`, i.e. exactly what the M=1 decode at the first new token uses, never from M. Row r attends keys <= ctx + r (bottom-right causal), the same key set as the M=1 call at ctx + r. Stage 2 is the unchanged M=1-order kernel with L := M. Caveat: if a decode sequence crosses a `blocks` threshold (e.g. N = 1024 -> 1025 for arch 's' with n_simds > 4 is 64 -> 128; 8192/32768/65536 similarly) the M=1 reference of later rows would use a different `blocks`; the rows kernel pins one value per call. The probe N values sit inside one threshold band (ctx+1 and ctx+M agree), so this is not exercised; the engine integration must define the sequential path's `blocks` the same way.

qmv_rows is MLX `qmv_fast` (bits 4, group 64: 2 simdgroups x 4 outputs, 16 K-values per lane per 512-block, simd_sum) with MR rows per threadgroup. Weight words, scales and biases of a K-block are loaded once and reused; each row keeps its own accumulators and accumulation order, so it is the M=1 order for every M. Requires N % 8 == 0, K % 512 == 0.

Both kernels are generated with straight-line per-row code (`@REP{...}@` expansion): no dynamically indexed register arrays. Rows beyond M are guarded, never computed on garbage that is stored.

## What is binding (falsifiers A and B)

Attention, N=32768, D=256, Hq=16, Hkv=2 (files `row_sharing_tuning_sdpa.out`, `row_sharing.out`):

- Putting R rows in one simdgroup so each K/V element is loaded once for R rows (the literal "read KV once"): M=2 R=2 1663 us vs R=1 630 us; M=8 R=2/4/8: 6481/7177/13092 us vs R=1-launch 2405 us. It is slower, not faster, and the slowdown grows with R.
- Ablation with the K/V loads removed (values synthesized, ALU work kept, `RT_ROWS_ABL=1`): M=1 340 -> 224 us; M=8 (R=2/4) 2761 us = 345 us/row. So loads are about a third of the M=1 cost, and the rest, ~225-345 us per row, is per-(row, key) instruction issue: the M=1 arithmetic requires per key per row an 8-FMA partial dot, a 32-lane `simd_sum` tree, two `fast::exp`, an 8-lane `o*factor + e*v` update. Sharing loads cannot remove those, and they are 16 heads x 32768 keys x ~45 simd instructions per row.
- Row-wise bytes: KV at 32k is 67 MB (M=1 moves it in 333 us = 201 GB/s, ~60% of the 326 GB/s that lm_head reaches). At M=8 the partials are an extra cost the idea did not count: 16 x 8 x 512 x 256 x 2 B = 33.5 MB written plus read by stage 2, because `blocks` = 512 must not change with M.
- So the limit is not KV bandwidth: it is the per-row simd issue rate dictated by reproducing the M=1 reduction order (lane-over-D with a `simd_sum` per key), plus partial traffic. Multi-row-per-simdgroup additionally loses the latency hiding the separate-simdgroup layout gets.

The shipped default (`RT_ROWS_R=1`, rows spread over simdgroups and row tiles in one launch) equals today's grouped cost (0.98-1.01x at 32k) with a single launch and no host-side slicing; it is bitwise invariant, but it is not an amortization. At small N it is slightly better than grouped (N=1024 M=32: 475 vs 562 us).

Quantized matmul (lm_head 248320x2048, 254 MB of weights + 32 MB scales/biases): M=1 868 us is bandwidth-bound (~330 GB/s). Extra rows cost ~450 us each once weights are in registers: M=2 950 us (1.09x, free), M=4 1819 us, M=8 3625 us (MR=4, two weight passes). Each additional row needs 64 FMAs + 16 x-conversions per lane per 512-block with no matrix hardware, because MMA reorders the sum. Attempt to hoist the exact int->float nibble conversions across rows made it worse (M=8 4356-4988 us, `row_sharing_tuning_qmv_hoist.out`); MR=8 with 8 rows in one pass spills (9187 us in the earlier tuning). At M=1 the port is also 1.23x slower than MLX's own qmv (868 vs 709 us).

## Cost tables (us per call, chained, ABBA-averaged; `row_sharing.out`)

paged_sdpa_rows vs today's paged_sdpa_grouped (base), N=32768, D=256:

| M | t(M) | t(M)/t(1) | grouped | t/grouped |
|---|---|---|---|---|
| 1 | 333.4 | 1.00 | 312.3 | 1.07 |
| 2 | 623.8 | 1.87 | 630.2 | 0.99 |
| 4 | 1195.6 | 3.59 | 1202.0 | 0.99 |
| 8 | 2360.7 | 7.08 | 2390.7 | 0.99 |
| 16 | 4673.5 | 14.02 | 4768.9 | 0.98 |
| 32 | 9298.4 | 27.89 | 9499.5 | 0.98 |

N=8192: M=1/2/4/8/16/32 = 124.6/204.7/360.4/663.8/1268.6/2514.1 us. N=1024: 77.8/91.4/109.0/162.6/266.9/474.8 us. D=128 N=1024: 42.1/52.2/74.5/134.6/214.9/370.5 us (full tables in `row_sharing.out`).

qmv_rows vs MLX non-invariant M-row `quantized_matmul` (base):

| shape | M=1 | 2 | 4 | 8 | 16 | 32 | t(8)/base(8) |
|---|---|---|---|---|---|---|---|
| lm_head 248320x2048 | 868.4 | 949.8 | 1818.6 | 3625.4 | 7221.3 | 17056.2 | 4.42 (base 820.3) |
| 2048x2048 | 15.2 | 18.1 | 24.6 | 37.4 | 65.5 | 110.1 | 2.24 (16.7) |
| 512x2048 (N=512, K=2048) | 12.8 | 13.4 | 15.9 | 19.2 | 24.8 | 35.7 | 1.74 (11.0) |
| K=512, N=2048 | 13.1 | 13.7 | 16.6 | 20.2 | 25.8 | 45.7 | 1.09 (18.5) |

## What this means for speculation (re-derived from measured numbers)

Verify step at N=32k, M=8: attention 10 x 2.36 ms = 23.6 ms (unchanged from today), lm_head +3.6 ms if invariant. The 2.6x projection is not reachable with M=1-order invariant kernels; the 1.16x estimate stands for attention. Row-invariant lm_head via qmv_rows costs 3.6 ms vs 0.82 ms non-invariant, and 5.4 ms for 8 M=1 repeats.

## Recommended next cycle

1. Stop trying to keep the M=1 reduction order for the heavy ops. Make invariance by construction the other way: define ONE canonical attention kernel (fixed `blocks`/tile schedule, simdgroup-matrix QK and PV so several rows share the per-key reduction instead of one `simd_sum` per row) and use it for M=1 decode as well, so row r is invariant because all M use the same kernel. Cost: U-BIT (bitwise vs MLX SDPA) is replaced by a gate against the new kernel plus an accuracy bound vs MLX; this is a decision for the owner.
2. For lm_head: do not make it bitwise. Run the MLX M-row matmul (820 us at M=8) and re-run only rows whose top-1/top-2 logit gap is inside a measured tie band through qmv_rows M=1 (1.1 ms per row, rare); the output the verifier consumes is argmax / accept decisions, so exactness is needed only near ties. Measure the divergence rate on real logits first.
3. Keep paged_sdpa_rows as the invariant single-launch fallback (it removes host slicing and is no slower than grouped).

## Environment records

`row_sharing.env` (final run): 2026-11-30T06:36:07Z, macOS 27.2.1 (26B131), Apple M5 Pro, AC power, loadavg 1.18, GPU util 0 %, git 9fc9b5f + this change, Apple clang 21.0.0. GPU lock `m1` held for every timing run. Tuning logs (`row_sharing_tuning_*.out`) were taken under the same lock on the same machine in the same session; their smoke runs cover N=1024 only. Inputs: seeded `mx::random`, bf16, random packed 4-bit weights with small positive scales (same as `ROW_INVARIANCE.md`).

## Reproduce

```
ROW_OUT=evidence/rt-m1/row_sharing.out ROW_ENV=evidence/rt-m1/row_sharing.env bash scripts/bench/row_invariance.sh --rows-only
```
Env knobs for tuning (read at call time, default shown): `RT_ROWS_R=1` rows per simdgroup, `RT_ROWS_TK=4`, `RT_ROWS_ABL=0` (1 = no KV loads, measurement only), `RT_QMV_MR=4` rows per weight pass, probe filters `ROWS_ONLY=<tags>` and `ROWS_N=<N>`.
