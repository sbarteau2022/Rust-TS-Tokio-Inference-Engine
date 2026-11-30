# B2 owned hot path: design

Status: proposed, 2026-11-30. Baseline (LIVE-MEASURED under GPU-idle quiet(), commit a5bbcea, LC8k, 3 runs): step_ms 14.880 / 15.050 / 14.971, median 14.971; bar 14.522.

## Problem
`execute()` in `native/rt/rt_mlx_model_executor.cpp` writes new K/V rows and GDN state back with `mx::slice_update` on the whole pool array between `take_device_array()` and `set_device_array()`, each followed by an extra `mx::eval` + `mx::synchronize`. Decode writeback is 1.6-2.0 ms of about 14.2 ms; a 2048-token prefill chunk spends 55-90 ms. The data moved is tiny; the cost is graph build, two extra evals, and pool re-formation.

## Architecture (binding)
PagePool/SnapshotStore stay C++ and own page lifetime, address space, generation tags and pins. MLX is a compute backend: it reads the pool buffer as a kernel input; it does not own or re-form it. No new MSL unless profiling shows the existing path is the limiter. Byte reuse stays gated by exact-prefix chain hash + generation (unchanged).

## Addressing contract (coordinator, binding)
The block table and every kernel/writeback address at base-page P0 granularity: one table entry per P0 block, page size PT = P0 at compile time. A future superpage (2^k contiguous base pages) is an allocator property only. The pool lookup, the in-place writeback and the table walk never assume an entry belongs to a full or contiguous superpage. Any contiguity fast path must verify contiguity per entry and fall back to per-P0 addressing. This campaign adds no contiguity fast path: the writeback addresses `blocks[b].index` per block and slot `t % P`.

## C1: pool ownership + in-place writeback
After the step's `mx::eval(outs)` + `synchronize`, the K/V outputs and GDN state are evaluated unified-memory arrays. Copy their rows straight into the persistent pool buffer on the CPU (the same host-write contract PagePool already uses in write_floats/spill/restore), using array strides and offset (outputs are transposed views). No MLX nodes, no take/set, no second eval. Per layer/block: K at `base + slot*Hkv*D`, V at `base + (P+slot)*Hkv*D` within the page row (unchanged layout). GDN: state then conv at `state_off_[layer]` in the snapshot row. Exactness: bf16->bf16 copy and bf16->f32 widening are bit-exact; any combination that needs rounding (f32 source into bf16 pool), FOSCAR int4 mode, and a draft-reject replay whose commit arrays are not yet evaluated use the existing path or are evaluated first, so E-ID cannot change. Generation and pin state are not touched. Failure mode: copy bounds are checked against block_count as before (RT_INVALID_ARGUMENT).
A Metal scatter kernel is held in reserve; it is added only if profiling shows the prefill CPU copy (~40 MB per 2048 chunk) is the limiter. Gate: writeback_ms <= 0.3 ms per decode step at 8k and 32k; E-ID bitwise.

## C2: remove no-op hot-path nodes
With C1 the pool re-formation nodes vanish. Then count graph nodes per decode step (profile line graph_nodes) and remove no-op reshape/astype/contiguous and per-step rebuilt constants (block table arrays) by identity-skipping where dtype/shape already match. Target: graph_nodes per decode step reduced >= 25% vs 2,973 and host_cpu_ms below baseline beyond noise; E-ID bitwise. If the measured reduction is < 25% after removing all provably no-op nodes, the honest result is falsified and reported.

## C3: persistent boundary state
Snapshot rows keep buffer and generation across steps; the next plan's state input is a slice of the persistent snapshot array (already no copy). Audit what is rebuilt per step (state/conv slice + reshape + astype for non-bf16) and drop the rebuild where the stored dtype already matches. Gate: E-ID bitwise; restart/hydration tests (native tests, store tests) still pass. Expected gain is small (read_state 0.015 ms); reported as measured.

## Gates and order
suite -> ubit -> eid -> step. A red suite blocks everything downstream. Metric step_ms = median over decode steps of eval_ms + writeback_ms (LC8k), bar 14.522. Per-cycle secondary numbers from RT_PROFILE: writeback_ms (8k and 32k), graph_nodes, host_cpu_ms. Evidence labels: gates LIVE-MEASURED; unit/native tests COMPONENT-TESTED.

## Falsifiers
C1: writeback_ms > 0.3 ms at 8k or 32k, or any E-ID difference. C2: node reduction < 25% or host_cpu_ms not below baseline noise. C3: any E-ID or hydration-test difference.
