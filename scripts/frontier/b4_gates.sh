#!/usr/bin/env bash
# Frontier-loop gates for track B4 (scheduler policy). Usage: scripts/frontier/b4_gates.sh <tests|unit|replay>
# CPU-only, deterministic, no clocks, no GPU. Each mode exits non-zero on failure.
#   tests  - the full Rust suite (all scheduler tests) must end ok with no FAILED/panicked.
#   unit   - the new B4 unit tests (names containing "b4_") must run (>= 1) and pass.
#   replay - the calibrated replay (test b4_replay_*) must print one B4-REPLAY line per
#            load and policy; the flag-not-wired check runs inside the replay tests.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"
# MLX SDK: use MLX_ROOT if set, else the nearest ancestor that holds vendor/mlx
# (gate runs inside frontier-loop workspaces, whose vendor/ lives in the worktree).
if [ -z "${MLX_ROOT:-}" ]; then
    d="$(pwd)"
    while [ "$d" != "/" ]; do
        if [ -d "$d/vendor/mlx" ]; then MLX_ROOT="$d/vendor/mlx"; break; fi
        d="$(dirname "$d")"
    done
fi
export MLX_ROOT
FEAT=(--release --features "rt-engine rt-mlx")
LOG="${TMPDIR:-/tmp}/b4_gate_$1.log"

case "${1:-}" in
tests)
    cargo test "${FEAT[@]}" 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tee "$LOG"
    if grep -q -E "FAILED|panicked|^error" "$LOG"; then exit 1; fi
    grep -q "^test result: ok" "$LOG"
    echo "tests=PASS"
    ;;
unit)
    cargo test "${FEAT[@]}" --lib b4_ 2>&1 | grep -E "^test |^test result|FAILED|panicked|^error" | tee "$LOG"
    if grep -q -E "FAILED|panicked|^error" "$LOG"; then exit 1; fi
    grep -q "^test result: ok\. [1-9][0-9]* passed" "$LOG"
    echo "unit=PASS"
    ;;
replay)
    cargo test "${FEAT[@]}" --lib b4_replay -- --nocapture --test-threads=1 2>&1 \
        | grep -E "B4-REPLAY|^test result|FAILED|panicked|^error" | tee "$LOG"
    if grep -q -E "FAILED|panicked|^error" "$LOG"; then exit 1; fi
    grep -q "^test result: ok\. [1-9][0-9]* passed" "$LOG"
    [ "$(grep -o "B4-REPLAY load=" "$LOG" | wc -l)" -ge 2 ]
    echo "replay=PASS"
    ;;
*)
    echo "usage: $0 <tests|unit|replay>"; exit 2 ;;
esac
