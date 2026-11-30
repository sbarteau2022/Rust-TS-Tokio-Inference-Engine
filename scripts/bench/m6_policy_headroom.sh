#!/usr/bin/env bash
# M6 round 1: storage-policy headroom simulation. Pure Rust, no GPU, deterministic.
# Prints one JSON line per (arm, seed) plus a per-seed gap line and one summary line.
# Env: M6_SEEDS="201 202 ..." (default: 7 dev seeds), M6_CAP_BLOCKS (default 12615 = 15.4 GiB / 64-token blocks),
# M6_SESSIONS (default 400 = workload W1; 90 = W1b, the pressure-gate-valid volume).
set -euo pipefail
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
cd "$(dirname "$0")/../.."
M6_SEEDS="${M6_SEEDS:-201 202 203 204 205 206 207}" M6_CAP_BLOCKS="${M6_CAP_BLOCKS:-12615}" M6_SESSIONS="${M6_SESSIONS:-400}" \
  cargo test --release --lib rt::m6_policy_sim::tests::m6_headroom_report -- --ignored --nocapture 2>/dev/null \
  | sed -n 's/^M6JSON //p'
