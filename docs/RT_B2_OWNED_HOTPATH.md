# B2 owned hot path: C1 in-place host writeback

Status: C1 candidate (2026-11-30). Evidence labels: timings LIVE-MEASURED (paired, same session, Qwen3.6Cyber); native tests COMPONENT-TESTED.

## What changed
`native/rt/rt_mlx_model_executor.cpp` no longer re-forms the KV page pool and the snapshot pool after each step. After the step's single `mx::eval` + `synchronize`, the committed K/V rows and GDN state/conv (evaluated unified-memory arrays, any strides) are copied straight into the persistent pool rows owned by `PagePool` / `SnapshotStore` through `host_row(index)` (bounds-checked pointer into the pool array). No `take_device_array` / `slice_update` / second and third `eval` / `set_device_array`. Per-layer copies run in parallel on GCD.

- Exactness: bf16 -> bf16 is a bit copy; bf16 -> f32 widening exact; f32 -> bf16 uses round-to-nearest-even (the rule `astype` applies). Verified bitwise: E-ID short set, old path (`RT_HOST_WRITEBACK_OFF=1`) vs new path, pass.
- Fallbacks to the previous graph writeback: FOSCAR int4 mode, source dtypes other than bf16/f32 (KV: bf16 only), `RT_HOST_WRITEBACK_OFF=1` (A/B switch). A draft-reject replay computes its committed state through the graph, evaluates it, then copies it.
- Generation and pin state are not touched; `host_row` checks bounds only (the replaced writeback did no generation check either).
- Profile line gains `host_wb=<bits>` (1 = KV host path, 2 = GDN host path).

## Addressing contract (owner, binding)
The block table and every address here are at base-page P0 granularity: one `blocks[b].index` per P0 block, slot `t % P`. Nothing assumes that an entry belongs to a full or contiguous superpage; there is no contiguity fast path. A future superpage is an allocator property only; any contiguity fast path must verify contiguity per entry and fall back to per-P0 addressing.

## Measurements (LIVE-MEASURED, paired alternating runs, same session, quiet machine)
| context | arm | step_ms (eval+writeback) | eval_ms | writeback_ms | prefill chunk writeback_ms |
|---|---|---|---|---|---|
| 8k | old (OFF) | 13.02 / 12.81 | 11.45 / 11.35 | 1.53 / 1.46 | 57-85 (earlier session) |
| 8k | C1 | 12.27 / 12.29 | 11.80 / 11.79 | 0.48 / 0.48 | 2-6 |
| 32k | old (OFF) | 15.04 | 13.54 | 1.49 | 41-48 |
| 32k | C1 | 14.43 / 14.52 | 13.89 / 13.96 | 0.49 / 0.50 | 1-2 |

graph_nodes unchanged (2,973: C1 removed per-step graph work only outside the counted forward graph); host_cpu_ms unchanged within noise.

## Falsifier outcome
H-C1 required writeback_ms <= 0.3 ms per decode step. Measured 0.48-0.50 ms (8k and 32k): the GDN recurrent state is 30 layers x 524,288 elements (about 94 MB read + written per step), so a copy design sits at the memory-bandwidth floor (about 0.5 ms); reaching 0.3 ms needs the recurrence kernel to write bf16 state into the pool itself, or snapshot slots to adopt the kernel's output buffer (C3), not a copy. An in-graph Metal scatter kernel was built and measured: eval grew by about 2 ms (net slower than the old path), so it was removed. Decode step gain is about 4-6 percent at 8k and 3.5 percent at 32k; the 2048-token prefill writeback falls from 41-85 ms to 1-6 ms.

## Not claimed
Pools are MLX-allocated arrays kept resident by the C++ owners, not separately created MTLBuffers; no residency-set claim. Absolute step_ms differs between sessions (machine state); only paired arms are comparable.

## C2: decode graph node cut (2026-11-30)
Evidence labels: node counts LIVE-MEASURED (RT_PROFILE `graph_nodes`, LC8k decode); timings LIVE-MEASURED paired; E-ID, verify COMPONENT-TESTED/LIVE (bitwise).

Node histogram (`RT_MLX_PROFILE=1 RT_MLX_PROFILE_NODES=1`, one `RT_NODES` line per step) showed the decode graph at 2,973 nodes: Reshape 502, QuantizedMatmul 391, Broadcast 220, RMSNorm 191, Arange 120, ... The cuts, all value-identical (same kernels, operand order and reduction axis; bitwise E-ID):
- `gather_qmm` was called without lhs indices, so MLX added an Arange + Broadcast (+ reshapes) to every one of the 3 calls per MoE layer (about 370 nodes). Decode now passes cached evaluated constants (zeros for the up/gate projections, iota for the down projection).
- L == 1 MoE (`moe_decode`) works on `[1, 1, H]` directly (no flatten / expand / squeeze / reshape views), fuses score normalisation, score weighting and the shared-expert `sigmoid * shared + routed + residual` into compiled elementwise ops (each intermediate still rounds to bf16 as in the separate ops).
- GDN q/k scale multiplies are one compiled op each (no scalar Broadcast); the gated-norm output is reshaped once instead of reshaping z and o.
- Paged single-token attention: `[Hq, 1, D]` is a plain reshape of `[1, 1, Hq, D]`, so q skips transpose + reshape and the attention output skips reshape + transpose + reshape.
General (prefill, verify, L > 1) paths are unchanged; `RT_MOE_GENERAL=1` forces the general MoE path for A/B.

Results (paired, interleaved, same session): graph_nodes 2,973 -> 2,213 (-25.6 percent); host_cpu_ms 5.05 -> 4.76 (-5.8 percent); step_ms median 12.31 -> 11.95 (ratio 0.971). E-ID short set old-vs-new bitwise pass; verify (accept/reject, D = 4 and 8) logits nrmse 0.0 across 9 runs.

## Pool access contract (C1 review follow-up)
`PagePool::host_row` / `SnapshotStore::host_row` refuse a pool array that is not the resident evaluated array the owner allocated (placeholder left by `take_device_array`, wrong size, unevaluated). A native unit test (`pool_host_row_writes_in_place_per_row_and_refuses_bad_access`, bf16 and f32) covers per-row writes, neighbour rows untouched, out-of-range and taken-array refusal.
