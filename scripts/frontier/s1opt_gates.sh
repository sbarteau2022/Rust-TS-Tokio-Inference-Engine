#!/usr/bin/env bash
# Frontier-loop gates for step #1 (S1-opt). Usage: scripts/frontier/s1opt_gates.sh <suite|ubit|eid|kernel>
# Gates run with a scrubbed environment, so PATH is set here. Each gate exits non-zero on failure.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"
FEAT=(--release --features "rt-engine rt-mlx")

quiet() {  # environment gate of the S1 preregistration, with amendment A1's wait (cap 600 s)
    local waited=0
    until pmset -g batt | awk 'NR==1' | grep -q "AC Power" \
        && awk -v l="$(sysctl -n vm.loadavg | awk '{print $2}')" 'BEGIN{exit !(l < 3.0)}' \
        && awk -v c="$(ps -Ao pcpu=,comm= -r | awk 'NR==1{print $1}')" 'BEGIN{exit !(c < 50.0)}'; do
        [ $waited -ge 600 ] && { echo "ENV-INVALID: machine not quiet after 600 s ($(ps -Ao pcpu=,comm= -r | head -1))"; return 1; }
        sleep 10; waited=$((waited + 10))
    done
}

case "${1:-}" in
suite)
    cargo test "${FEAT[@]}" 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tee /tmp/s1opt_suite.log
    if grep -q -E "FAILED|panicked|^error" /tmp/s1opt_suite.log; then exit 1; fi
    grep -q "^test result: ok" /tmp/s1opt_suite.log
    native/rt/tests/run_tests.sh 2>&1 | grep -E "summary|FAIL" | tee /tmp/s1opt_native.log
    grep -q "8 passed, 0 failed" /tmp/s1opt_native.log
    native/rt/tests/run_mlx_tests.sh 2>&1 | tail -1 | tee /tmp/s1opt_mlx.log
    grep -q "PASS" /tmp/s1opt_mlx.log
    echo "suite=PASS"
    ;;
ubit)
    native/rt/tests/run_paged_decode_tests.sh 2>&1 | grep -E "^U-BIT|^U-V|FAIL" | tee /tmp/s1opt_ubit.log
    grep -q "^U-BIT: [0-9]* pass, 0 fail, [0-9]* skipped (unsupported shapes), negative controls ok" /tmp/s1opt_ubit.log
    grep -q "^U-V: [0-9]* pass, 0 fail" /tmp/s1opt_ubit.log
    echo "ubit=PASS"
    ;;
eid)
    cargo build "${FEAT[@]}" --example rt_s1_gates >/tmp/s1opt_build.log 2>&1 || { tail -20 /tmp/s1opt_build.log; exit 1; }
    B=./target/release/examples/rt_s1_gates; M="$HOME/models/Qwen3.6Cyber"
    RT_MLX_PAGED_METAL=0 "$B" trace "$M" frontier_B short >/dev/null 2>&1
    env -u RT_MLX_PAGED_METAL "$B" trace "$M" frontier_S1 short >/dev/null 2>&1
    "$B" compare frontier_B frontier_S1 | tee /tmp/s1opt_eid.json
    rm -rf evidence/rt-s1/frontier_B evidence/rt-s1/frontier_S1 evidence/rt-s1/compare_frontier_B_frontier_S1.json
    grep -q '"pass":true' /tmp/s1opt_eid.json
    echo "eid=PASS"
    ;;
kernel)
    MLX_ROOT=vendor/mlx; OUT=${TMPDIR:-/tmp}/rt-tests; mkdir -p "$OUT"
    clang++ -std=c++20 -O2 -Wall -Wextra -Werror -Inative/rt -isystem "$MLX_ROOT/include" \
        native/rt/tests/bench_s1_paged_vs_sdpa.cpp native/rt/rt_paged_sdpa.cpp -o "$OUT/bench_s1_gate" \
        -L"$MLX_ROOT/lib" -lmlx -Wl,-rpath,"$(cd "$MLX_ROOT/lib" && pwd)" 2>&1 | grep -v "ld: warning" || true
    quiet
    "$OUT/bench_s1_gate" --gate
    quiet
    ;;
*)
    echo "usage: $0 <suite|ubit|eid|kernel>"; exit 2 ;;
esac
