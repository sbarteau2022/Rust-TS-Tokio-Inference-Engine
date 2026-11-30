#!/usr/bin/env bash
# Frontier-loop gates for campaign B2 (owned hot path). Usage: scripts/frontier/b2_gates.sh <suite|ubit|eid|step>
# Gates run with a scrubbed environment, so PATH is set here. Each gate exits non-zero on failure.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"
FEAT=(--release --features "rt-engine rt-mlx")

quiet() {  # environment gate of the S1 preregistration, with amendment A1's wait (cap 600 s)
    local waited=0
    until pmset -g batt | awk 'NR==1' | grep -q "AC Power" \
        && awk -v l="$(sysctl -n vm.loadavg | awk '{print $2}')" 'BEGIN{exit !(l < 3.0)}' \
        && awk -v c="$(ps -Ao pcpu=,comm= -r | awk 'NR==1{print $1}')" 'BEGIN{exit !(c < 50.0)}' \
        && [ "$(ioreg -r -d 1 -c IOAccelerator | grep -o '"Device Utilization %"=[0-9]*' | head -1 | cut -d= -f2)" -lt 10 ] \
        && ! pgrep -f "b1_gates.sh" >/dev/null; do
        [ $waited -ge 600 ] && { echo "ENV-INVALID: machine not quiet after 600 s ($(ps -Ao pcpu=,comm= -r | head -1))"; return 1; }
        sleep 10; waited=$((waited + 10))
    done
}

case "${1:-}" in
suite)
    cargo test "${FEAT[@]}" 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tee /tmp/b2_suite.log
    if grep -q -E "FAILED|panicked|^error" /tmp/b2_suite.log; then exit 1; fi
    grep -q "^test result: ok" /tmp/b2_suite.log
    native/rt/tests/run_tests.sh 2>&1 | grep -E "summary|FAIL" | tee /tmp/b2_native.log
    grep -q "8 passed, 0 failed" /tmp/b2_native.log
    native/rt/tests/run_mlx_tests.sh 2>&1 | tail -1 | tee /tmp/b2_mlx.log
    grep -q "PASS" /tmp/b2_mlx.log
    echo "suite=PASS"
    ;;
ubit)
    native/rt/tests/run_paged_decode_tests.sh 2>&1 | grep -E "^U-BIT|^U-V|FAIL" | tee /tmp/b2_ubit.log
    grep -q "^U-BIT: [0-9]* pass, 0 fail, [0-9]* skipped (unsupported shapes), negative controls ok" /tmp/b2_ubit.log
    grep -q "^U-V: [0-9]* pass, 0 fail" /tmp/b2_ubit.log
    echo "ubit=PASS"
    ;;
eid)
    cargo build "${FEAT[@]}" --example rt_s1_gates >/tmp/b2_build.log 2>&1 || { tail -20 /tmp/b2_build.log; exit 1; }
    B=./target/release/examples/rt_s1_gates; M="$HOME/models/Qwen3.6Cyber"
    RT_MLX_PAGED_METAL=0 "$B" trace "$M" frontier_B short >/dev/null 2>&1
    env -u RT_MLX_PAGED_METAL "$B" trace "$M" frontier_S1 short >/dev/null 2>&1
    "$B" compare frontier_B frontier_S1 | tee /tmp/b2_eid.json
    rm -rf evidence/rt-s1/frontier_B evidence/rt-s1/frontier_S1 evidence/rt-s1/compare_frontier_B_frontier_S1.json
    grep -q '"pass":true' /tmp/b2_eid.json
    echo "eid=PASS"
    ;;
step)
    # Amendment A2: paired ratio. Baseline = committed HEAD built in a scratch worktree; current = working tree.
    # Runs interleave base,cur,base,cur,base,cur (LC8k); prints step_ratio = median(cur step_ms) / median(base step_ms).
    TMP=${TMPDIR:-/tmp}; TMP=${TMP%/}; BASE="$TMP/b2-base"; HEAD_SHA=$(git rev-parse HEAD)
    if [ -d "$BASE" ]; then git -C "$BASE" checkout -q --detach -f "$HEAD_SHA"; else git worktree add -f --detach "$BASE" "$HEAD_SHA" >/dev/null 2>&1; fi
    mkdir -p "$BASE/vendor" "$BASE/db"
    ln -sfn "$(pwd)/vendor/mlx" "$BASE/vendor/mlx"
    [ -e db/surreal ] && ln -sfn "$(pwd)/db/surreal" "$BASE/db/surreal"
    (cd "$BASE" && cargo build "${FEAT[@]}" --example rt_s1_gates) >/tmp/b2_build_base.log 2>&1 || { tail -20 /tmp/b2_build_base.log; exit 1; }
    cargo build "${FEAT[@]}" --example rt_s1_gates >/tmp/b2_build.log 2>&1 || { tail -20 /tmp/b2_build.log; exit 1; }
    BIN_BASE="$BASE/target/release/examples/rt_s1_gates"; BIN_CUR="$(pwd)/target/release/examples/rt_s1_gates"
    SURREAL_PIDS=$(pgrep -f "surreal-db start" || true)
    trap '[ -n "$SURREAL_PIDS" ] && kill -CONT $SURREAL_PIDS 2>/dev/null || true' EXIT
    run_one() {  # $1 = binary, $2 = log; waits for B1 silence, then quiet() (incl. GPU idle) before the run
        while pgrep -f "b1_gates.sh|rt-wt-b1" >/dev/null; do sleep 10; done
        [ -n "$SURREAL_PIDS" ] && kill -STOP $SURREAL_PIDS
        quiet
        RT_MLX_PROFILE=1 "$1" timing "$HOME/models/Qwen3.6Cyber" LC8k 2>"$2" >/dev/null
        [ -n "$SURREAL_PIDS" ] && kill -CONT $SURREAL_PIDS
        awk '/RT_S1_TIMING_DECODE_BEGIN/{on=1; next} /RT_S1_TIMING_DECODE_END/{on=0} on && /RT_PROFILE/ {
                e=""; w="";
                for(i=1;i<=NF;i++){ if($i ~ /^eval_ms=/){e=substr($i,9)} if($i ~ /^writeback_ms=/){w=substr($i,14)} }
                print e+w }' "$2" | sort -n | awk '{a[NR]=$1} END{ if(NR==0){exit 1}
                m=(NR%2)?a[(NR+1)/2]:(a[NR/2]+a[NR/2+1])/2; printf "%.3f\n", m }'
    }
    BS=(); CS=()
    for i in 1 2 3; do
        BS+=("$(run_one "$BIN_BASE" /tmp/b2_step_base$i.log)")
        CS+=("$(run_one "$BIN_CUR" /tmp/b2_step_cur$i.log)")
    done
    quiet
    echo "base_step_ms=${BS[*]} cur_step_ms=${CS[*]}"
    med() { printf '%s\n' "$@" | sort -n | awk '{a[NR]=$1} END{print a[int((NR+1)/2)]}'; }
    mb=$(med "${BS[@]}"); mc=$(med "${CS[@]}")
    awk -v c="$mc" -v b="$mb" 'BEGIN{ printf "step_ratio=%.4f\n", c/b }'
    ;;
*)
    echo "usage: $0 <suite|ubit|eid|step>"; exit 2 ;;
esac
