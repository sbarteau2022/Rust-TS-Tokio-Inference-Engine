#!/usr/bin/env bash
# Gate T-V (H-S1V), amendment A2 of docs/RT_S1_PAGED_DECODE_PREREGISTRATION.md:
# verify-step time (D = 8, L = 9) of arm B (gather) vs arm S1V (RT_MLX_PAGED_METAL=1 RT_MLX_PAGED_VERIFY=1) on LC8k and
# LC32k, 16 verify steps x 5 repeats per arm, arm order alternated across
# processes (one engine per process). Step time = sum of the RT_PROFILE phases
# (gather + read_state + build + eval + writeback + sample) for L=1 steps.
# Environment gate (AC, load < 3, no process > 50% CPU) checked before and after
# every process; any failure makes the run ENV-INVALID. Amendment A1: before each
# process the script waits (poll 10 s, cap 600 s) for the gate to hold.
#
# Usage: native/rt/tests/run_s1_timing.sh [ckpt]   (default ~/models/Qwen3.6Cyber)
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../../.."

CKPT=${1:-$HOME/models/Qwen3.6Cyber}
BIN=./target/release/examples/rt_s1_gates
[ -x "$BIN" ] || { echo "build first: cargo build --release --features \"rt-engine rt-mlx\" --example rt_s1_gates" >&2; exit 1; }

env_ok() {
    pmset -g batt | awk 'NR==1' | grep -q "AC Power" || return 1
    awk -v l="$(sysctl -n vm.loadavg | awk '{print $2}')" 'BEGIN{exit !(l < 3.0)}' || return 1
    awk -v c="$(ps -Ao pcpu=,comm= -r | awk 'NR==1{print $1}')" 'BEGIN{exit !(c < 50.0)}' || return 1
}
env_json() {
    printf '{"env":{"phase":"%s","ac_power":%s,"loadavg1":%s,"top_process_cpu":%s,"top_process":"%s","utc":"%s"}}\n' "$1" \
        "$(pmset -g batt | awk 'NR==1' | grep -q 'AC Power' && echo true || echo false)" \
        "$(sysctl -n vm.loadavg | awk '{print $2}')" "$(ps -Ao pcpu=,comm= -r | awk 'NR==1{print $1}')" \
        "$(ps -Ao pcpu=,comm= -r | awk 'NR==1{print $2}' | xargs basename)" "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
}

DIR=evidence/rt-s1v-timing
mkdir -p "$DIR"
TS=$(date -u +%Y%m%dT%H%M%SZ)
RECEIPT="$DIR/$TS.jsonl"
LOGDIR="$DIR/$TS"
mkdir -p "$LOGDIR"
printf '{"prereg":"docs/RT_S1_PAGED_DECODE_PREREGISTRATION.md","prereg_sha256":"%s","commit":"%s","dirty":%s,"bin_sha256":"%s","hw":"%s","os":"%s"}\n' \
    "$(shasum -a 256 docs/RT_S1_PAGED_DECODE_PREREGISTRATION.md | cut -d' ' -f1)" "$(git rev-parse HEAD)" \
    "$([ -z "$(git status --porcelain -- native src examples build.rs Cargo.toml)" ] && echo false || echo true)" \
    "$(shasum -a 256 "$BIN" | cut -d' ' -f1)" "$(sysctl -n machdep.cpu.brand_string) $(($(sysctl -n hw.memsize) / 1073741824))GB" \
    "$(sw_vers -productVersion)" > "$RECEIPT"

valid=true
for prompt in LC8k LC32k; do
    for rep in 1 2 3 4 5; do
        if [ $((rep % 2)) -eq 1 ]; then order="B S1V"; else order="S1V B"; fi
        for arm in $order; do
            # Amendment A1: wait (poll 10 s, cap 600 s) for the gate to hold before starting.
            waited=0
            until env_ok || [ $waited -ge 600 ]; do sleep 10; waited=$((waited + 10)); done
            printf '{"a1_wait_s":%d,"phase":"start %s rep%d %s"}\n' "$waited" "$prompt" "$rep" "$arm" >> "$RECEIPT"
            env_json "start $prompt rep$rep $arm" >> "$RECEIPT"
            env_ok || valid=false
            log="$LOGDIR/${prompt}_rep${rep}_${arm}.log"
            if [ "$arm" = S1V ]; then
                RT_MLX_PAGED_METAL=1 RT_MLX_PAGED_VERIFY=1 RT_MLX_PROFILE=1 "$BIN" verify-timing "$CKPT" "$prompt" 2> "$log"
            else
                env -u RT_MLX_PAGED_METAL -u RT_MLX_PAGED_VERIFY RT_MLX_PROFILE=1 "$BIN" verify-timing "$CKPT" "$prompt" 2> "$log"
            fi
            env_json "end $prompt rep$rep $arm" >> "$RECEIPT"
            env_ok || valid=false
            awk -v p="$prompt" -v r="$rep" -v a="$arm" '
                /RT_S1_TIMING_DECODE_BEGIN/ {on=1; k=0; next}
                /RT_S1_TIMING_DECODE_END/ {on=0}
                on && /^RT_PROFILE seq/ {
                    t=0; mode=""
                    for (i=1;i<=NF;i++) { split($i,kv,"=");
                        if (kv[1] ~ /_ms$/) t+=kv[2];
                        if (kv[1]=="attn_paged_verify" || kv[1]=="attn_gather") mode=mode kv[1] "=" kv[2] " " }
                    printf "{\"prompt\":\"%s\",\"rep\":%d,\"arm\":\"%s\",\"step\":%d,\"step_ms\":%.3f,\"modes\":\"%s\"}\n", p, r, a, k++, t, mode
                }' "$log" >> "$RECEIPT"
        done
    done
done

python3 - "$RECEIPT" "$valid" <<'EOF' | tee -a "$RECEIPT"
import json, sys, statistics as st
rows = [json.loads(l) for l in open(sys.argv[1]) if '"step_ms"' in l]
valid = sys.argv[2] == "true"
def q(xs, p):
    xs = sorted(xs); i = (len(xs) - 1) * p; lo = int(i); hi = min(lo + 1, len(xs) - 1)
    return xs[lo] + (xs[hi] - xs[lo]) * (i - lo)
summary = {}
for prompt in ("LC8k", "LC32k"):
    for arm in ("B", "S1V"):
        xs = [r["step_ms"] for r in rows if r["prompt"] == prompt and r["arm"] == arm]
        xs1 = [r["step_ms"] for r in rows if r["prompt"] == prompt and r["arm"] == arm and r["step"] > 0]
        summary[f"{prompt}/{arm}"] = {"n": len(xs), "median_ms": round(st.median(xs), 3), "p10_ms": round(q(xs, .1), 3),
                                      "p90_ms": round(q(xs, .9), 3), "median_ms_excl_first_step": round(st.median(xs1), 3)}
h = {p: summary[f"{p}/S1V"]["median_ms"] < summary[f"{p}/B"]["median_ms"] for p in ("LC8k", "LC32k")}
complete = all(summary[k]["n"] == 80 for k in summary)
verdict = "ADMITTED" if (valid and complete) else ("ENV-INVALID" if not valid else "INCOMPLETE")
print(json.dumps({"summary": summary, "H-S1V_S1V_lower": h,
                  "H-S1V": ("PASS" if all(h.values()) else "FALSIFIED") if verdict == "ADMITTED" else "UNDECIDED",
                  "verdict": verdict}))
EOF
echo "receipt: $RECEIPT"
