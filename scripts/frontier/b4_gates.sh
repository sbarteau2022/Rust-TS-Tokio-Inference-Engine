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
contract)
    # Amendment A3: superpage addressing-contract tests (A2) must exist (>= 4) and pass.
    cargo test "${FEAT[@]}" --lib b4_superpage -- --test-threads=1 2>&1 | grep -E "^test |^test result|FAILED|panicked|^error" | tee "$LOG"
    if grep -q -E "FAILED|panicked|^error" "$LOG"; then exit 1; fi
    n=$(grep -c -E "^test .*b4_superpage.* \.\.\. ok" "$LOG")
    [ "$n" -ge 4 ] || { echo "contract: only $n superpage tests"; exit 1; }
    echo "contract=PASS"
    ;;
items)
    # Amendment A4: items d and e exist and pass (>= 2 tests each: b4_srpt_*, b4_prefixhit_*, b4_memsplit_*).
    cargo test "${FEAT[@]}" --lib b4_ -- --test-threads=1 2>&1 | grep -E "^test |^test result|FAILED|panicked|^error" | tee "$LOG"
    if grep -q -E "FAILED|panicked|^error" "$LOG"; then exit 1; fi
    for k in srpt prefixhit memsplit; do n=$(grep -c -E "^test .*b4_${k}_.* \.\.\. ok" "$LOG"); [ "$n" -ge 2 ] || { echo "items: only $n b4_${k}_ tests"; exit 1; }; done
    echo "items=PASS"
    ;;
replay)
    cargo test "${FEAT[@]}" --lib b4_replay -- --nocapture --test-threads=1 2>&1 \
        | grep -E "B4-REPLAY|^test result|FAILED|panicked|^error" | tee "$LOG"
    if grep -q -E "FAILED|panicked|^error" "$LOG"; then exit 1; fi
    grep -q "^test result: ok\. [1-9][0-9]* passed" "$LOG"
    [ "$(grep -o "B4-REPLAY load=" "$LOG" | wc -l)" -ge 4 ]
    # Amendment A2: primary score = candidate P99 TBT at 80% load (minimize);
    # hard guard = candidate P99 TTFT <= baseline P99 TTFT * 1.02 at every load.
    v() { grep "B4-REPLAY load=$1 policy=$2 " "$LOG" | sed -E "s/.* $3=([0-9]+).*/\1/"; }
    for L in 50 80; do
        b=$(v $L baseline p99_ttft_ms); c=$(v $L candidate p99_ttft_ms)
        [ -n "$b" ] && [ -n "$c" ] || { echo "replay: missing rows at load $L"; exit 1; }
        if [ $((c * 100)) -gt $((b * 102)) ]; then echo "TTFT-GUARD-FAIL load=$L candidate=${c}ms baseline=${b}ms"; exit 1; fi
    done
    echo "p99_tbt_ms=$(v 80 candidate p99_tbt_ms)"
    echo "p99_ttft80_ms=$(v 80 candidate p99_ttft_ms)"
    echo "replay=PASS"
    ;;
*)
    echo "usage: $0 <tests|unit|replay>"; exit 2 ;;
esac
