#!/usr/bin/env bash
# Gate T kernel level (H-S1a), docs/RT_S1_PAGED_DECODE_PREREGISTRATION.md.
# Builds and runs native/rt/tests/bench_s1_paged_vs_sdpa.cpp. Environment gate as in the
# Split-KV harness (AC power, load < 3, no process > 50% CPU) at start and end; amendment A1:
# wait (poll 10 s, cap 600 s) for the gate before starting.
#
# Usage: native/rt/tests/run_s1_kernel_bench.sh [--smoke]
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../../.."

CXX=${CXX:-clang++}
MLX_ROOT=${MLX_ROOT:-vendor/mlx}
OUT_DIR=${OUT_DIR:-${TMPDIR:-/tmp}/rt-tests}
mkdir -p "$OUT_DIR"
"$CXX" -std=c++20 -O2 -Wall -Wextra -Werror -Inative/rt -isystem "$MLX_ROOT/include" \
    native/rt/tests/bench_s1_paged_vs_sdpa.cpp native/rt/rt_paged_sdpa.cpp -o "$OUT_DIR/bench_s1_paged_vs_sdpa" \
    -L"$MLX_ROOT/lib" -lmlx -Wl,-rpath,"$(cd "$MLX_ROOT/lib" && pwd)"

env_ok() {
    pmset -g batt | awk 'NR==1' | grep -q "AC Power" || return 1
    awk -v l="$(sysctl -n vm.loadavg | awk '{print $2}')" 'BEGIN{exit !(l < 3.0)}' || return 1
    awk -v c="$(ps -Ao pcpu=,comm= -r | awk 'NR==1{print $1}')" 'BEGIN{exit !(c < 50.0)}' || return 1
}
env_json() {
    printf '{"env":{"phase":"%s","ac_power":%s,"loadavg1":%s,"top_process_cpu":%s,"utc":"%s"}}\n' "$1" \
        "$(pmset -g batt | awk 'NR==1' | grep -q 'AC Power' && echo true || echo false)" \
        "$(sysctl -n vm.loadavg | awk '{print $2}')" "$(ps -Ao pcpu=,comm= -r | awk 'NR==1{print $1}')" \
        "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
}

if [ "${1:-}" = "--smoke" ]; then
    "$OUT_DIR/bench_s1_paged_vs_sdpa" --smoke
    exit 0
fi

DIR=evidence/rt-s1-kernel
mkdir -p "$DIR"
RECEIPT="$DIR/$(date -u +%Y%m%dT%H%M%SZ).jsonl"
printf '{"prereg":"docs/RT_S1_PAGED_DECODE_PREREGISTRATION.md","prereg_sha256":"%s","commit":"%s","bench_sha256":"%s","kernel_sha256":"%s"}\n' \
    "$(shasum -a 256 docs/RT_S1_PAGED_DECODE_PREREGISTRATION.md | cut -d' ' -f1)" "$(git rev-parse HEAD)" \
    "$(shasum -a 256 native/rt/tests/bench_s1_paged_vs_sdpa.cpp | cut -d' ' -f1)" \
    "$(shasum -a 256 native/rt/rt_paged_sdpa.cpp | cut -d' ' -f1)" > "$RECEIPT"
waited=0
until env_ok || [ $waited -ge 600 ]; do sleep 10; waited=$((waited + 10)); done
printf '{"a1_wait_s":%d}\n' "$waited" >> "$RECEIPT"
env_json start >> "$RECEIPT"
valid=true
env_ok || valid=false
"$OUT_DIR/bench_s1_paged_vs_sdpa" >> "$RECEIPT"
env_json end >> "$RECEIPT"
env_ok || valid=false
python3 - "$RECEIPT" "$valid" <<'EOF' | tee -a "$RECEIPT"
import json, sys
rows = [json.loads(l) for l in open(sys.argv[1])]
valid = sys.argv[2] == "true" and all(r["sanity"]["valid"] for r in rows if "sanity" in r)
med = {(r["ctx"], r["arm"], r["mode"]): r["median_us"] for r in rows if "arm" in r}
h = {}
for ctx in (8192, 32768, 131072):
    s1, b0 = med.get((ctx, "S1K", "chain32")), med.get((ctx, "B0", "chain32"))
    h[str(ctx)] = None if s1 is None else round(s1 / b0, 3)
ok = all(v is not None and v <= 1.10 for v in h.values())
print(json.dumps({"H-S1a_ratio_S1K_over_B0_chain32": h,
                  "H-S1a": ("PASS" if ok else "FALSIFIED") if valid else "UNDECIDED",
                  "verdict": "ADMITTED" if valid else "ENV-INVALID"}))
EOF
echo "receipt: $RECEIPT"
