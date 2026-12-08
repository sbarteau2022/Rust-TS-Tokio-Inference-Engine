#!/usr/bin/env bash
# P-C8: type-check the generated prediction-operator bindings under --strict with each given
# tsc. consumer.ts must compile; must_fail.ts must be rejected.
# Usage: scripts/predict/check_bindings.sh /path/to/tsc [/path/to/tsc ...]
set -u
cd "$(dirname "$0")/ts-check"
FLAGS=(--strict --noEmit --target es2020 --module esnext --moduleResolution bundler --skipLibCheck)
status=0
for tsc in "$@"; do
  v=$("$tsc" --version 2>&1)
  if "$tsc" "${FLAGS[@]}" consumer.ts; then ok=pass; else ok=FAIL; status=1; fi
  if "$tsc" "${FLAGS[@]}" must_fail.ts >/dev/null 2>&1; then neg="FAIL (accepted)"; status=1; else
    n=$("$tsc" "${FLAGS[@]}" must_fail.ts 2>&1 | grep -c "error TS"); neg="rejected with $n errors"; fi
  echo "$v: consumer $ok; must_fail $neg"
done
exit $status
