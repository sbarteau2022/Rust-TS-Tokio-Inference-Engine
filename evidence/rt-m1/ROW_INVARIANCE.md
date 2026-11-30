# M1 row-invariance scoping diagnostic

Evidence label: **LIVE-MEASURED** (this machine, this build, 2026-11-30). Measurement only; no engine behaviour changed.
Note: `docs/RT_MASTER_TODO.md` (section M1) is not present in this worktree (branch base 6387095); scope here follows
`docs/RT_COMPLETION_PLAN.md` section 4 (P1) and bound B-4.

## Question
For each op on the decode/verify path, is row r of an M-row call bitwise equal to the same row computed alone (M=1)?
M in 1,2,3,4,5,8,9,16,32. Comparison is on raw bf16 bit patterns (memcpy to uint16_t). Attention reference for row r is the
M=1 call over keys [0, N+r+1), i.e. what sequential decode does; paged ops use a pool holding all N+32 tokens with the
M=1 reference at ctx=N+r.

## Command
```
scripts/bench/row_invariance.sh            # builds probe, waits for quiet machine, holds GPU lock m1, runs
```
Probe: `native/rt/tests/probe_row_invariance.cpp` (clang++ -std=c++20 -O2 -Wall -Wextra -Werror, links vendor/mlx, MLX_VERSION_NUMERIC 32005).
Raw output: `evidence/rt-m1/row_invariance.out` (one JSON line per op/shape/M, then tables). Inputs: seeded `mx::random` (seed 0x4D31),
bf16 activations; 4-bit affine group-64 weights from random packed words with small positive scales (valid, deterministic; not the
real checkpoint, so bit patterns of values differ from the model, but kernel selection and reduction order depend only on shapes).

## Environment record
```
date_utc 2026-11-30T06:07:21Z
os ProductName:		macOS ProductVersion:		27.2.1 BuildVersion:		26B131 
cpu Apple M5 Pro
power Now drawing from 'AC Power'
loadavg { 1.42 1.90 1.92 }
gpu_util_pct 0
git 6387095 rt-m1-invariance
cc Apple clang version 21.0.0 (clang-2100.4.1.1)
mlx_version_numeric 32005, gpu arch applegpu_g17s
```
Quiet gate passed before the run (AC power, load < 3, GPU utilization < 10%).

## Result tables (full run)
```
SUMMARY (= bitwise equal to M=1 rows, X(ulp)@row = first diverging row, '-' not run, 'n/a' unsupported)
op                         shape                                                      1       2       3       4       5       8       9      16      32
rms_norm                   x[M,2048] w[2048]                                          =       =       =       =       =       =       =       =       =
rms_norm_head              x[1,16,M,256] w[256]                                       =       =       =       =       =       =       =       =       =
softmax_experts            x[M,256] precise                                           =       =       =       =       =       =       =       =       =
topk_expert_indices(u32)   softmax+argpartition x[M,256] k=8                          =       =       =       =       =       =       =       =       =
rope                       q[1,16,M,256] dims=64 offset=4096+r                        =       =       =       =       =       =       =       =       =
rope                       q[1,16,M,256] dims=256 offset=4096+r                       =       =       =       =       =       =       =       =       =
quantized_matmul           x[M,2048] w4g64[2048,2048]                                 =    X1@0    X1@0 X30657@0 X30714@0 X30714@0 X30714@0 X30795@0 X30795@0
quantized_matmul           x[M,2048] w4g64[512,2048]                                  =       =       =  X135@0 X30366@0 X30626@0 X30626@0 X30631@0 X30631@0
quantized_matmul           x[M,2048] w4g64[256,2048]                                  =       =       =       =       =       =       =       =       =
quantized_matmul           x[M,512] w4g64[2048,512]                                   =       =       =       =       = X30517@0 X30517@0 X30517@0 X30517@0
quantized_matmul           x[M,2048] w4g64[248320,2048]                               =   X16@0   X16@0 X30933@0 X30933@0 X30933@0 X30933@0 X30933@0 X30963@0
gather_qmm_up              x[M,2048] experts[256,512,2048] top8                       =       =       =       =       =       =       =       =       =
gather_qmm_down            x[M,8,512] experts[256,2048,512] top8 per-expert-x         =       =       =       =       =       =       =       =       =
sdpa                       q[1,16,M,256] kv[1,2,N+M,256] N=1024                       =       =       =       = X29112@0 X29112@0 X29531@0 X29531@0 X29635@0
paged_sdpa                 q[16,M,256] paged-pool N=1024                              =       =       =       =     n/a     n/a     n/a     n/a     n/a
paged_sdpa_grouped         q[16,M,256] paged-pool N=1024                              =       =       =       =       =       =       =       =       =
sdpa                       q[1,16,M,256] kv[1,2,N+M,256] N=8192                       =       =       =       = X28723@0 X28704@0 X29185@0 X29185@0 X29185@0
paged_sdpa                 q[16,M,256] paged-pool N=8192                              =       =       =       =     n/a     n/a     n/a     n/a     n/a
paged_sdpa_grouped         q[16,M,256] paged-pool N=8192                              =       =       =       =       =       =       =       =       =
sdpa                       q[1,16,M,256] kv[1,2,N+M,256] N=32768                      =       =       =       = X28193@0 X28359@0 X28819@0 X29031@0 X29031@0
paged_sdpa                 q[16,M,256] paged-pool N=32768                             =       =       =       =     n/a     n/a     n/a     n/a     n/a
paged_sdpa_grouped         q[16,M,256] paged-pool N=32768                             =       =       =       =       =       =       =       =       =

COST (us per op instance, chained): M-row call vs M repeated M=1 calls
op                         shape                                                  M      M-row    M x M=1   ratio
rms_norm                   x[M,2048] w[2048]                                      4       12.4       17.9    1.44
rms_norm                   x[M,2048] w[2048]                                      8       11.9       16.7    1.41
rms_norm_head              x[1,16,M,256] w[256]                                   4       22.4       30.5    1.36
rms_norm_head              x[1,16,M,256] w[256]                                   8       24.4       45.8    1.88
softmax_experts            x[M,256] precise                                       4        9.4       13.2    1.41
softmax_experts            x[M,256] precise                                       8        9.2       13.3    1.45
topk_expert_indices(u32)   softmax+argpartition x[M,256] k=8                      4       12.4       16.0    1.28
topk_expert_indices(u32)   softmax+argpartition x[M,256] k=8                      8       11.9       29.0    2.44
rope                       q[1,16,M,256] dims=64 offset=4096+r                    4       14.7       19.3    1.31
rope                       q[1,16,M,256] dims=64 offset=4096+r                    8       15.1       34.0    2.25
rope                       q[1,16,M,256] dims=256 offset=4096+r                   4       11.9       16.0    1.34
rope                       q[1,16,M,256] dims=256 offset=4096+r                   8       12.3       29.4    2.39
quantized_matmul           x[M,2048] w4g64[2048,2048]                             4       15.4       27.0    1.75
quantized_matmul           x[M,2048] w4g64[2048,2048]                             8       15.6       43.5    2.79
quantized_matmul           x[M,2048] w4g64[512,2048]                              4       10.5       18.3    1.74
quantized_matmul           x[M,2048] w4g64[512,2048]                              8       10.6       23.3    2.20
quantized_matmul           x[M,2048] w4g64[256,2048]                              4       10.7       16.6    1.55
quantized_matmul           x[M,2048] w4g64[256,2048]                              8       11.4       19.5    1.71
quantized_matmul           x[M,512] w4g64[2048,512]                               4       11.7       18.5    1.58
quantized_matmul           x[M,512] w4g64[2048,512]                               8       18.2       23.9    1.32
quantized_matmul           x[M,2048] w4g64[248320,2048]                           4      798.6     2679.5    3.36
quantized_matmul           x[M,2048] w4g64[248320,2048]                           8      821.3     5423.1    6.60
gather_qmm_up              x[M,2048] experts[256,512,2048] top8                   4       60.0       66.1    1.10
gather_qmm_up              x[M,2048] experts[256,512,2048] top8                   8      153.3      138.4    0.90
gather_qmm_down            x[M,8,512] experts[256,2048,512] top8 per-expert-x     4       89.7       70.9    0.79
gather_qmm_down            x[M,8,512] experts[256,2048,512] top8 per-expert-x     8      150.0      146.3    0.98
sdpa                       q[1,16,M,256] kv[1,2,N+M,256] N=1024                   4       91.4       78.5    0.86
sdpa                       q[1,16,M,256] kv[1,2,N+M,256] N=1024                   8       62.3      135.9    2.18
paged_sdpa                 q[16,M,256] paged-pool N=1024                          4      106.4      102.7    0.96
paged_sdpa_grouped         q[16,M,256] paged-pool N=1024                          4      107.7      102.7    0.95
paged_sdpa_grouped         q[16,M,256] paged-pool N=1024                          8      164.6      183.8    1.12
sdpa                       q[1,16,M,256] kv[1,2,N+M,256] N=8192                   4      297.8      261.2    0.88
sdpa                       q[1,16,M,256] kv[1,2,N+M,256] N=8192                   8      125.1      490.5    3.92
paged_sdpa                 q[16,M,256] paged-pool N=8192                          4      362.8      367.2    1.01
paged_sdpa_grouped         q[16,M,256] paged-pool N=8192                          4      363.7      362.3    1.00
paged_sdpa_grouped         q[16,M,256] paged-pool N=8192                          8      680.4      693.4    1.02
sdpa                       q[1,16,M,256] kv[1,2,N+M,256] N=32768                  4      939.3     1043.4    1.11
sdpa                       q[1,16,M,256] kv[1,2,N+M,256] N=32768                  8      343.9     1982.8    5.76
paged_sdpa                 q[16,M,256] paged-pool N=32768                         4     1210.0     1192.4    0.99
paged_sdpa_grouped         q[16,M,256] paged-pool N=32768                         4     1209.7     1193.2    0.99
paged_sdpa_grouped         q[16,M,256] paged-pool N=32768                         8     2419.0     2363.1    0.98
```
Reading the table: `=` bitwise equal for every row; `X<ulp>@<row>` diverges, max bf16 ordinal distance and first diverging row.
The ulp figures near 30000 are cancellation artefacts: an output that sums to near zero carries a different absolute rounding error, which is
a huge ordinal distance. The extent is better read from `elems_diverging/elems_total` in the JSON: for M>=4 about 37-47% of output
elements differ for qmm and 43-67% for MLX SDPA at M>=5 (a different accumulation order, not a rare tie). For qmm at M=2,3 only 1-16 ulp
on a handful of elements (0.0%), i.e. a different kernel variant with a nearly identical order.

## SCOPE VERDICT
| Op (decode/verify path) | Row-invariant for M=1..32? | Action |
|---|---|---|
| rms_norm (hidden and per-head) | yes, all M | none |
| softmax over expert axis | yes | none |
| top-k expert indices (softmax + argpartition) | yes (identical indices) | none |
| fast::rope (dims 64 and 256, per-row offset) | yes | none |
| gather_qmm up/down (MoE, incl. engine sort path at L*k>=64) | **yes, all M** | none (do not build a replacement) |
| rt::paged_sdpa_grouped (S1V) | **yes, all M, N up to 32768** | none; this is the invariant attention path |
| rt::paged_sdpa (single-group) | yes where supported (M<=4); unsupported M>=5 | route M>4 through grouped |
| quantized_matmul, K=2048,N=2048 | **no** from M=2 (1 ulp), badly from M=4 | needs row-invariant replacement |
| quantized_matmul, K=2048,N=512 | **no** from M=4 | needs replacement |
| quantized_matmul, K=2048,N=256 (router gate) | yes, all M | none |
| quantized_matmul, K=512,N=2048 (shared-expert down) | **no** from M=8 | needs replacement |
| quantized_matmul, K=2048,N=248320 (lm_head) | **no** from M=2 (16 ulp), M>=4 gross | needs replacement |
| mx::fast::scaled_dot_product_attention (MLX) | yes M<=4; **no** from M=5 (all N) | not needed if the paged grouped path is used for decode/verify |

Scope: the whole replacement problem reduces to **dense quantized_matmul** (attention/linear projections, shared expert, lm_head).
MoE experts, attention (via paged_sdpa_grouped), norms, router softmax/top-k and rope are already invariant. Which dense qmm shapes
diverge depends on the shape (N=256 is safe, K=2048 N=2048 is not): the replacement must be either one kernel family that fixes the
reduction order to the M=1 (qmv) order for any M, or a per-shape dispatch pinned to the M=1 kernel. Only the layers with
Qwen3.6 attention/linear-attention projections not probed here (GatedDelta/linear-attn input and output projections; q/k/v/o shapes
other than 2048x2048) are unmeasured; add them to the probe's qmm list before sign-off. MLX version is pinned (0.32.5); this verdict must be re-run on any MLX bump.

## COST NOTE (input to B-4)
Per op instance, microseconds, chained 4-16 instances per eval, alternating order, median of 15 samples (M-row call vs M repeated M=1 calls):

| op | M | M-row | M x M=1 | repeated / M-row |
|---|---|---|---|---|
| qmm 2048x2048 | 4 / 8 | 15.4 / 15.6 | 27.0 / 43.5 | 1.75x / 2.79x |
| qmm 512x2048 | 4 / 8 | 10.5 / 10.6 | 18.3 / 23.3 | 1.74x / 2.20x |
| qmm 2048x512 (K=512) | 4 / 8 | 11.7 / 18.2 | 18.5 / 23.9 | 1.58x / 1.32x |
| qmm lm_head 248320x2048 | 4 / 8 | 798.6 / 821.3 | 2679.5 / 5423.1 | 3.36x / 6.60x |
| MLX sdpa N=1024 | 4 / 8 | 91.4 / 62.3 | 78.5 / 135.9 | 0.86x / 2.18x |
| MLX sdpa N=8192 | 4 / 8 | 297.8 / 125.1 | 261.2 / 490.5 | 0.88x / 3.92x |
| MLX sdpa N=32768 | 4 / 8 | 939.3 / 343.9 | 1043.4 / 1982.8 | 1.11x / 5.76x |
| paged_sdpa_grouped N=32768 (the invariant path) | 4 / 8 | 1209.7 / 2419.0 | 1193.2 / 2363.1 | 0.99x / 0.98x |

Invariant ops (norm, softmax, rope, gather_qmm, paged grouped) are shown in the JSON for completeness and need no replacement.
Reading it for B-4:
- Naive invariance for dense qmm (M=1 kernel repeated) costs 1.3-2.8x on the small projections (these are dispatch/latency bound, 10-20 us each, so
  the absolute cost is small) but **3.4x at M=4 and 6.6x at M=8 for the lm_head**, because the 254 MB weight is re-read M times. Naive repeat is
  therefore not viable for the lm_head; it needs a kernel that reads weights once and reduces each row in the M=1 order (or verifies only the sampled row set).
- Invariant attention already exists and costs about M x the M=1 call (group size is 4 rows at gqa 8). At N=32768 and M=8 it is
  2419 us against 344 us for MLX's non-invariant tiled kernel (7x). That attention gap, not the matmuls, is the larger B-4 risk at long context:
  verify of L=8 costs about 8 decode-steps of attention, so speculation gains at 32k must come from the matmul/MoE weight traffic amortisation only.
- gather_qmm M-row vs repeated is about equal (0.8-1.1x): MoE weight reads are per selected expert either way, so no speculation saving there at these M,
  while it is already invariant.
Caveats: small-op times are dispatch-dominated and noisy by a few us; the cost numbers are per-op, not end-to-end (the engine-level step cost is the B-4 test,
not this note). Random weights; real checkpoints do not change shapes or kernel choice.
