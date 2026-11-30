# B1 amendments (dated; hypotheses and thresholds unchanged)
- 2026-11-30 A1 (environment only): quiet() in scripts/frontier/b1_gates.sh gains a GPU-idle condition
  (`ioreg` IOAccelerator "Device Utilization %" < 10) and refuses to start while `b2_gates.sh step` runs. Gates and
  thresholds unchanged. Effect: loop restore samples taken while another campaign used the GPU (round 2, 21:43-21:49,
  overlapping B2 activity) are superseded by the re-measurement below.
- 2026-11-30 A0 (scope, before any candidate): src/rt/engine.rs added to scope (bf16 element-count defect); see PREREGISTRATION.md.
