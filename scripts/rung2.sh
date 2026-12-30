#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Rung 2: SingleStepTests 65x02, "6502" on Mos6502 and "nes6502" on the RP2A03,
# 2,560,000 cases each (LIMIT=N for the first N cases of each opcode).
# Usage: scripts/rung2.sh [CORPUS_DIR]
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
CORPUS=${1:-"$ROOT/external/6502-python/tests/6502_test_vectors"}
cargo build --release -q --manifest-path "$ROOT/Cargo.toml"
CASES=$((256 * (${LIMIT:-10000} < 10000 ? ${LIMIT:-10000} : 10000)))
output=$("$ROOT/target/release/sst" "$CORPUS" ${LIMIT:+--limit "$LIMIT"} --jobs "${JOBS:-8}") || {
    status=$?
    echo "$output"
    exit "$status"
}
echo "$output"
for set in 6502 nes6502; do # an empty or cut corpus has no failures either
    if [ "$CASES" = 0 ] || ! grep -qx "$set: $CASES passed, 0 failed / $CASES cases" <<< "$output"; then
        echo "rung 2: the $set set did not run its $CASES cases" >&2
        exit 1
    fi
done
