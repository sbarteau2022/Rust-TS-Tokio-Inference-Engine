#!/usr/bin/env bash
# Frontier-loop gates for track B1 (SSD KV tier). Usage: scripts/frontier/b1_gates.sh <suite|eid|restore|corrupt|sched>
# Owner-approved gates (docs/RT_BATCHING_TRACKS_DESIGN.md, track B1). Gates run with a scrubbed environment.
#   suite   : cargo test (rt-engine rt-mlx) + native 8/0 + MLX tests, plus the disk/ssd store unit tests
#   eid     : prompt decoded after restoring its prefix from the SSD tier == from scratch (logits sha256 per step)
#   restore : restore(32k prefix) / recompute prefill(32k) -> prints ratio=<x> (min 0.05, minimize)
#   corrupt : a flipped byte in a page file is rejected by digest, the block is recomputed, the run succeeds
#   sched   : end-to-end through the real scheduler driver: persist -> SSD prefix hit -> decode; logits sha256 == recompute
# A red suite blocks every other gate (owner rule): they refuse to run unless the last suite run was green.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"
FEAT=(--release --features "rt-engine rt-mlx")
FEAT_ST=(--release --features "rt-engine rt-mlx rt-stores")
M="$HOME/models/Qwen3.6Cyber"
STATUS=/tmp/b1_suite.status

quiet() {  # environment gate of the S1 preregistration, with amendment A1's wait (cap 600 s)
    local waited=0
    until pmset -g batt | awk 'NR==1' | grep -q "AC Power" \
        && awk -v l="$(sysctl -n vm.loadavg | awk '{print $2}')" 'BEGIN{exit !(l < 3.0)}' \
        && awk -v c="$(ps -Ao pcpu=,comm= -r | awk 'NR==1{print $1}')" 'BEGIN{exit !(c < 50.0)}' \
        && [ "$(ioreg -r -d 1 -c IOAccelerator | grep -o '"Device Utilization %"=[0-9]*' | head -1 | cut -d= -f2)" -lt 10 ] \
        && ! pgrep -f "b2_gates.sh step" >/dev/null; do
        [ $waited -ge 600 ] && { echo "ENV-INVALID: machine not quiet after 600 s ($(ps -Ao pcpu=,comm= -r | head -1))"; return 1; }
        sleep 10; waited=$((waited + 10))
    done
}

require_suite() {
    if [ "$(cat "$STATUS" 2>/dev/null || echo MISSING)" != "PASS" ]; then
        echo "BLOCKED: the last suite run is not green ($(cat "$STATUS" 2>/dev/null || echo MISSING)); nothing downstream runs"
        exit 1
    fi
}

build_gate() {
    cargo build "${FEAT_ST[@]}" --example rt_b1_gates >/tmp/b1_build.log 2>&1 || { tail -30 /tmp/b1_build.log; exit 1; }
}

case "${1:-}" in
suite)
    echo FAIL > "$STATUS"
    cargo test "${FEAT[@]}" 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tee /tmp/b1_suite.log
    if grep -q -E "FAILED|panicked|^error" /tmp/b1_suite.log; then exit 1; fi
    grep -q "^test result: ok" /tmp/b1_suite.log
    cargo test "${FEAT_ST[@]}" --lib store:: 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tee /tmp/b1_suite_store.log
    if grep -q -E "FAILED|panicked|^error" /tmp/b1_suite_store.log; then exit 1; fi
    grep -q "^test result: ok" /tmp/b1_suite_store.log
    native/rt/tests/run_tests.sh 2>&1 | grep -E "summary|FAIL" | tee /tmp/b1_native.log
    grep -q "8 passed, 0 failed" /tmp/b1_native.log
    native/rt/tests/run_mlx_tests.sh 2>&1 | tail -1 | tee /tmp/b1_mlx.log
    grep -q "PASS" /tmp/b1_mlx.log
    echo PASS > "$STATUS"
    echo "suite=PASS"
    ;;
eid)
    require_suite
    build_gate
    ./target/release/examples/rt_b1_gates eid "$M" | tee /tmp/b1_eid.json
    grep -q '"pass":true' /tmp/b1_eid.json
    echo "eid=PASS"
    ;;
corrupt)
    require_suite
    build_gate
    ./target/release/examples/rt_b1_gates corrupt "$M" | tee /tmp/b1_corrupt.json
    grep -q '"pass":true' /tmp/b1_corrupt.json
    echo "corrupt=PASS"
    ;;
sched)
    require_suite
    build_gate
    ./target/release/examples/rt_b1_gates sched "$M" | tee /tmp/b1_sched.json
    grep -q '"pass":true' /tmp/b1_sched.json
    echo "sched=PASS"
    ;;
restore)
    require_suite
    build_gate
    SPID=$(pgrep -f "surreal-db start" | head -1 || true)
    resume() { [ -n "${SPID:-}" ] && kill -CONT "$SPID" 2>/dev/null || true; }
    trap resume EXIT
    quiet
    [ -n "$SPID" ] && kill -STOP "$SPID"
    ./target/release/examples/rt_b1_gates restore "$M" | tee /tmp/b1_restore.log
    resume
    quiet
    grep -E "^ratio=[0-9.]+" /tmp/b1_restore.log | tail -1
    ;;
*)
    echo "usage: $0 <suite|eid|restore|corrupt|sched>"; exit 2 ;;
esac
