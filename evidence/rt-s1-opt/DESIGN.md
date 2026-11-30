# S1-opt design (frontier campaign #1)

Status: PROPOSED. Baseline: commit b16d528, gate ratio 2.2197 (S1K 1057.02 us / B0 476.20 us, chain32, ctx 32768, Hq 16, Hkv 2, D 256, P 16, bf16, applegpu_g17s).

## Goal and gates
- Kernel gate: median S1K/B0 chain32 ratio <= 1.10 at ctx 32768 (3 repeats); stretch <= 1.00.
- S1K bitwise equal to B0 (bench sanity, exit 6 otherwise); U-BIT 0 fail with negative controls; U-V 0 fail; E-ID pass; full suite green.
- Bound: 67.1 MB K+V per step (2 x 32768 x 2 x 256 x 2 B). Gate 1.10 => S1K <= 523.8 us => >= 128 GB/s effective. B0 reaches 141 GB/s on this GPU.

## Invariants (bitwise safety)
1. TK, blocks, thread-to-key assignment and the per-thread key visiting order are unchanged.
2. No floating-point expression changes. Only integer address arithmetic and load scheduling change.
3. Every specialisation has a generic fallback: unknown P, blocks % P != 0, or pool >= 2^31 elements use today's path.

## Changes (one per cycle, kept only on a gate gain)
C1 Hoisted 32-bit addressing (kVec2p1, kVec1).
- Template params PT (compile-time page tokens, 0 = runtime) and OFF32 (bool).
- Paged range [0, ctx) runs first, without the i<ctx branch; the tail [ctx, N) (at most n_new <= 8 keys) runs after it. Per-thread order stays increasing i because the tail keys are all > ctx-1.
- When blocks % P == 0: pos = block_idx % P and the in-page term base = slot_base + (plane*P+pos)*Hkv*D + kvh*D are loop-invariant; blk advances by blocks/P per step. Per key: one table load and one 32-bit multiply-add.
- Host selects OFF32 when pool.size() < 2^31; PT = 16 when page_tokens == 16, else 0.
- Falsifier: ratio improves by < 0.3 => ALU is not dominant; go to C2.
C2 Table prefetch: load bt[] for the next TK group before issuing the current group's K/V loads (software pipelining). Integer only.
C3 Precompiled kernels: build the instantiations into a metallib at build time and load it instead of the JIT source. Scored by a separate first-call latency receipt (cold process, median of 5), not the ratio gate.

## Receipts
Each cycle: diff, gate JSON (ratio x3, bitwise flag), U-BIT/U-V counts, E-ID compare, suite summary, quiet-env record, commit hash. Failures go to the failure ledger.

## Out of scope
Pass-2 reduce (no K/V reads), prefill (gather path stays; copy share ~3%), Metal 4.1 Split-KV ablation.
