#!/usr/bin/env bash
# macOS only: compile rt_paged_attention.metal offline (G1) and run the GPU
# gate test_metal_attention.mm against the CPU reference (G2-G4).
set -euo pipefail
cd "$(dirname "$0")/../../.."
OUT="${RT_METAL_OUT:-$(mktemp -d)}"
xcrun -sdk macosx metal -std=metal3.1 -fno-fast-math -Wall -Werror \
    -c native/rt/rt_paged_attention.metal -o "$OUT/rt_paged_attention.air"
xcrun -sdk macosx metallib "$OUT/rt_paged_attention.air" -o "$OUT/rt_paged_attention.metallib"
echo "G1 PASS: compiled $OUT/rt_paged_attention.metallib"
${CXX:-clang++} -std=c++20 -fobjc-arc -Wall -Wextra -Werror -fsanitize=address,undefined \
    -fno-sanitize-recover=all -g -DRT_TESTING -Inative/rt \
    native/rt/tests/test_metal_attention.mm native/rt/rt_attention_reference.cpp \
    native/rt/rt_page_pool.cpp native/rt/rt_plan_validator.cpp \
    -framework Metal -framework Foundation -o "$OUT/test_metal_attention"
RT_METALLIB="$OUT/rt_paged_attention.metallib" "$OUT/test_metal_attention"
