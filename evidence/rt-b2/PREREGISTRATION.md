# B2 owned hot path: preregistration

Frozen at stage approval; changes only by dated amendment.

## Baseline (LIVE-MEASURED, 2026-11-30, commit a5bbcea, GPU-idle quiet(), B1 absent)
step_ms (median over 16 decode steps of eval_ms + writeback_ms, LC8k) = 14.880, 15.050, 14.971; median 14.971. Bar = 0.97 x 14.971 = 14.522 (minimize; every repeat median over 3 repeats must average at or under the bar as the harness computes). Baseline suite = PASS (cargo test, native 8/0, MLX PASS). Profile baseline (evidence/rt-batching-probes): writeback_ms 1.6-2.0 (8k decode), graph_nodes 2973, host_cpu_ms ~7.

## Hypotheses and falsifiers
- H-C1: CPU in-place scatter of K/V rows and GDN state into the persistent pools drops writeback_ms to <= 0.3 ms per decode step at 8k and at 32k (median of 16 decode steps, RT_MLX_PROFILE lines), with E-ID bitwise equal. Falsified by writeback_ms > 0.3 at either context or any E-ID difference.
- H-C2: removing per-step pool re-formation and provably no-op nodes reduces graph_nodes per decode step by >= 25% vs 2,973 (<= 2,229) and host_cpu_ms below baseline beyond run-to-run noise; E-ID bitwise. Falsified by a smaller reduction or no host_cpu_ms change beyond noise.
- H-C3: persistent boundary state re-attach without rebuild keeps E-ID bitwise and hydration/restart tests green. Falsified by any difference or failing test. Gain reported as measured, none promised.
- H-STEP: step_ms <= 14.522 (>= 3% below baseline median) at the end of the campaign.
- H-SUITE: cargo test --release --features "rt-engine rt-mlx" green; native run_tests.sh "8 passed, 0 failed"; run_mlx_tests.sh PASS; ubit gate green. A red suite blocks every later gate and any result produced after it is void; failures are never accepted as pre-existing without root cause.

## Environment
quiet() guard (AC power, load < 3, top process < 50 percent, cap 600 s) before and after timing; wait until pgrep -f "b1_gates.sh|rt-wt-b1" is empty first; surreal-db SIGSTOP only during timing, always SIGCONT. Model Qwen3.6Cyber, page_tokens 16, prefill chunk 2048. No VM runtimes; native tests and gates only.

## Addressing contract (coordinator, binding)
Block table and every kernel/writeback address at base-page P0 granularity (PT = P0, one entry per P0 block). Superpages are an allocator property: no code path assumes an entry is part of a full or contiguous superpage; any contiguity fast path verifies contiguity per entry and falls back to per-P0 addressing. This campaign adds none.

## Not claimed
No claim beyond Qwen3.6Cyber on this Mac; 32k writeback is measured with an ad-hoc LC32k timing run outside the owner step gate; C1 uses a CPU copy into the MLX-allocated persistent pool buffer (C++ PagePool owns lifetime and generation), not a separately allocated MTLBuffer; no residency-set claim. Labels: gates = LIVE-MEASURED; native/unit tests = COMPONENT-TESTED.

## Stop rules
Two strikes (two failed cycles without kept gain) or redesign_required: stop and report.

## Dated amendment A1 (2026-11-30, environment only, before any candidate; recorded in rev1, carried into rev2)
Owner request: the machine must be silent on CPU and GPU during timing. `quiet()` in `scripts/frontier/b2_gates.sh` additionally requires GPU device utilization < 10 percent (`ioreg -r -d 1 -c IOAccelerator`, "Device Utilization %") and no `b1_gates.sh` process. Gates, metric, bar (14.573) and all thresholds are unchanged. The three pre-amendment baseline runs (14.947 / 15.353 / 15.024) may have overlapped B1 GPU work (run 2 started as B1's bench began) and are voided: the baseline is re-measured under the amended quiet() and, if its median differs, the bar is re-derived as 0.97 x new median by a further dated amendment before any candidate runs.
Re-measured under the amended quiet(): 14.880 / 15.050 / 14.971, median 14.971, so the bar is re-derived as 0.97 x 14.971 = 14.522 and the loop was re-set (rev 2) with that bar before any candidate ran. (A first re-measure attempt deadlocked with B1's quiet(), which waits on `b2_gates.sh step` while ours waited on `b1_gates.sh`; the wait for B1 now happens before the gate process starts.)

## Dated amendment A2 (2026-11-30, environment + measurement only; owner-approved, after cycle 1 kept as receipt b10683ce)
Absolute step_ms bars are confounded by machine-state drift between sessions (same old code measured about 15.0 ms in one session and about 12.9 ms in another). The step gate is replaced by a paired ratio. `scripts/frontier/b2_gates.sh step` builds the committed HEAD in a scratch worktree ($TMPDIR/b2-base, vendor/mlx and db/surreal symlinked, never committed) and the current working tree, then runs them interleaved base,cur,base,cur,base,cur (LC8k, quiet() including GPU-idle before each run) and prints `step_ratio=<median(cur step_ms) / median(base step_ms)>`. Metric `step_ratio=([0-9.]+)`, direction minimize, min 1.0 (must not be slower), repeats 3. Before a cycle both builds are the same code, so the ratio is about 1.0; a kept cycle must lower it beyond measured noise. The suite, ubit and eid gates, their thresholds and the C2/C3 targets (graph_nodes -25 percent, E-ID bitwise, restart/hydration gates) are unchanged. Stored noise and baseline were cleared so they are re-measured under the ratio gate.

## Scope and gates
Only these paths may be created or modified by implementation work. `scripts/frontier/b2_gates.sh` is outside the scope.

```scope
{"allowed_paths": ["native/rt/rt_mlx_model_executor.cpp", "native/rt/rt_page_pool.cpp", "native/rt/rt_page_pool.h", "native/rt/rt_snapshot_store.cpp", "native/rt/rt_snapshot_store.h", "native/rt/tests/", "README.md", "docs/RT_B2_OWNED_HOTPATH.md", "evidence/rt-b2/", ".gitignore"]}
```

```gates
[
 {"name":"suite","cmd":"bash scripts/frontier/b2_gates.sh suite","timeout_sec":3000},
 {"name":"ubit","cmd":"bash scripts/frontier/b2_gates.sh ubit","timeout_sec":1800},
 {"name":"eid","cmd":"bash scripts/frontier/b2_gates.sh eid","timeout_sec":3000},
 {"name":"step","cmd":"bash scripts/frontier/b2_gates.sh step","timeout_sec":3000,"metric":"step_ratio=([0-9.]+)","direction":"minimize","min":1.0,"repeats":3}
]
```
