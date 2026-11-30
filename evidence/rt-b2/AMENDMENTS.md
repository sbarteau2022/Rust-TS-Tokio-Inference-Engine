# B2 amendments (dated)

## A1 (2026-11-30, environment only)
quiet() additionally requires GPU device utilization < 10 percent and no b1_gates.sh process. Thresholds unchanged. See frontier-loop/PREREGISTRATION.md.

## A2 (2026-11-30, environment + measurement only; owner-approved, after cycle 1 kept as receipt b10683ce)
Absolute step_ms bars are confounded by machine-state drift between sessions (same old code measured about 15.0 ms in one session and about 12.9 ms in another). The step gate is replaced by a paired ratio. `scripts/frontier/b2_gates.sh step` builds the committed HEAD in a scratch worktree ($TMPDIR/b2-base, vendor/mlx and db/surreal symlinked, never committed) and the current working tree, then runs them interleaved base,cur,base,cur,base,cur (LC8k, quiet() including GPU-idle before each run) and prints `step_ratio=<median(cur step_ms) / median(base step_ms)>`. Metric `step_ratio=([0-9.]+)`, direction minimize, min 1.0 (must not be slower), repeats 3. Before a cycle both builds are the same code, so the ratio is about 1.0; a kept cycle must lower it beyond measured noise. The suite, ubit and eid gates, their thresholds and the C2/C3 targets (graph_nodes -25 percent, E-ID bitwise, restart/hydration gates) are unchanged. Stored noise and baseline were cleared so they are re-measured under the ratio gate.
