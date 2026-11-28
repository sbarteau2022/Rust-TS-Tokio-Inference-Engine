#!/usr/bin/env bash
# Stores slice-1 gates (S1-S3) against a throwaway in-memory SurrealDB. PROPOSED.
#
# Starts the installed SurrealDB binary in `memory` mode on a free loopback
# port with random throwaway root credentials, runs the `#[ignore]`d live
# tests in src/rt/store/live_tests.rs, then stops the server. Nothing is
# written to disk and the live :8000 instance is never contacted.
#
# Usage: scripts/rt_stores_gate.sh [extra cargo test args]
#   SURREAL_BIN overrides the binary (default: newest ~/.surrealdb/components/db/*/surreal-db).
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
export PATH="$HOME/.cargo/bin:$PATH"

BIN=${SURREAL_BIN:-$(ls -d "$HOME"/.surrealdb/components/db/*/surreal-db 2>/dev/null | sort -V | tail -1)}
[ -x "$BIN" ] || { echo "no SurrealDB binary (set SURREAL_BIN)"; exit 2; }

PORT=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
[ "$PORT" != 8000 ] || { echo "refusing port 8000"; exit 2; }
USER_NAME="gate_$(openssl rand -hex 4)"
PASS="$(openssl rand -hex 24)"
LOG=$(mktemp -t rt-surreal-gate.XXXXXX)

"$BIN" start --log warn --bind "127.0.0.1:$PORT" --username "$USER_NAME" --password "$PASS" memory >"$LOG" 2>&1 &
SPID=$!
cleanup() { kill "$SPID" 2>/dev/null || true; wait "$SPID" 2>/dev/null || true; rm -f "$LOG"; }
trap cleanup EXIT

for _ in $(seq 1 100); do
    if curl -s -o /dev/null "http://127.0.0.1:$PORT/health"; then break; fi
    sleep 0.1
done
curl -sf -o /dev/null "http://127.0.0.1:$PORT/health" || { echo "SurrealDB did not start:"; cat "$LOG"; exit 1; }
echo "ephemeral SurrealDB $("$BIN" version) on 127.0.0.1:$PORT (memory)"

RT_GATE_SURREAL_URL="http://127.0.0.1:$PORT" RT_GATE_SURREAL_USER="$USER_NAME" RT_GATE_SURREAL_PASS="$PASS" \
    cargo test --features rt-stores --lib rt::store::live_tests -- --ignored --test-threads=1 "$@"
