#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The fork's gate: every kept change passes all of it. In order:
#   cargo fmt --check and cargo clippy --release --all-targets -D warnings, with the
#     rustup stable toolchain, as CI runs them;
#   cargo test (rung 5, the frame carrying a toy part, and the doc tests);
#   rung 2, SingleStepTests 65x02 on both parts, every case (2,560,000 each);
#   rung 3, Dormann's functional and decimal tests natively;
#   rung 1, Dormann in lockstep with 6502-python (300,000 boundaries, both parts);
#   rung 4, the interrupt, reset, JAM and DMA scenarios in lockstep with 6502-python;
#   the lockstep against 6502-rust itself (tools/reflock): Dormann on both
#     parts, plain and stalled, to the traps; random programs and the NES-shaped
#     loop under random interrupts, stalls, resets and state round trips; every
#     bus access, the frame each callback sees, every boundary's state and cycles.
# --faults then runs scripts/seeded_faults.py, which must catch every fault.
# Where things are (defaults: this checkout's external/, then the siblings
# 6502-rust and 6502-python):
#   REFERENCE  a 6502-python checkout with a .venv (scripts/fetch_6502python.sh)
#   VECTORS    SingleStepTests' 65x02 corpus (6502/v1, nes6502/v1)
#   DORMANN    the Dormann binaries (bin_files/6502_functional_test.bin, 6502_decimal_test.bin)
# JOBS (default 4) runs that many at a time, under nice.
# SKIP_PYTHON=1 leaves out rungs 1 and 4 (and then this is not the whole ladder).
# Usage: scripts/ladder.sh [--faults]
set -euo pipefail
FAULTS=0
for arg in "$@"; do
    case $arg in
        --faults) FAULTS=1 ;;
        *) echo "usage: scripts/ladder.sh [--faults]" >&2; exit 2 ;;
    esac
done
ROOT=$(cd "$(dirname "$0")/.." && pwd)
UP=$(dirname "$ROOT")
JOBS=${JOBS:-4}
first() { for d in "$@"; do [ -e "$d" ] && { echo "$d"; return; }; done; echo "$1"; }
REFERENCE=${REFERENCE:-$(first "$ROOT/external/6502-python" "$UP/6502-rust/external/6502-python")}
VECTORS=${VECTORS:-$(first "$REFERENCE/tests/6502_test_vectors" "$UP/6502-python/tests/6502_test_vectors")}
DORMANN=${DORMANN:-$(first "$REFERENCE/tests/dormann/bin_files" "$UP/6502-python/tests/dormann/bin_files")}
DORMANN=${DORMANN%/bin_files}
PYTHON=$REFERENCE/.venv/bin/python
export JOBS
began=$SECONDS
failed=0
step() { echo "== $1 ($((SECONDS - began)) s)"; }
echo "commit $(git -C "$ROOT" rev-parse --short HEAD)$(git -C "$ROOT" diff --quiet HEAD -- src tools bench Cargo.toml || echo ' (dirty)'), reference $(git -C "$REFERENCE" rev-parse --short HEAD 2>/dev/null || echo none)"

step "cargo fmt --check, cargo clippy -D warnings"
STABLE_BIN="$(rustup run stable rustc --print sysroot)/bin"
PATH="$STABLE_BIN:$PATH" nice cargo fmt --manifest-path "$ROOT/Cargo.toml" --check || failed=1
PATH="$STABLE_BIN:$PATH" nice cargo clippy -j "$JOBS" -q --release --all-targets \
    --manifest-path "$ROOT/Cargo.toml" -- -D warnings || failed=1

step "cargo test (rung 5)"
nice cargo build -j "$JOBS" --release -q --manifest-path "$ROOT/Cargo.toml"
nice cargo test -j "$JOBS" --release -q --manifest-path "$ROOT/Cargo.toml" 2>&1 | grep -E "^test result|FAILED|panicked" || failed=1

step "rung 2: SingleStepTests"
nice "$ROOT/target/release/sst" "$VECTORS" --jobs "$JOBS" || failed=1

step "rung 3: Dormann natively"
nice "$ROOT/target/release/dormann" "$DORMANN/bin_files/6502_functional_test.bin" "$DORMANN/6502_decimal_test.bin" || failed=1

if [ "${SKIP_PYTHON:-0}" != 1 ]; then
    step "rung 1: Dormann in lockstep with 6502-python"
    nice "$ROOT/scripts/rung1.sh" "$DORMANN" "$PYTHON" | tail -1 | grep -q "^4 of 4 scenarios identical" \
        && echo "4 of 4 scenarios identical" || { echo "rung 1 FAILED"; failed=1; }
    step "rung 4: interrupts, resets, JAM and DMA in lockstep with 6502-python"
    out=$(nice "$ROOT/scripts/rung4.sh" "$PYTHON" | tail -1)
    echo "$out"
    case $out in "11 of 11 scenarios identical") ;; *) failed=1 ;; esac
fi

step "lockstep against 6502-rust (tools/reflock)"
nice cargo build -j "$JOBS" --release -q --manifest-path "$ROOT/tools/reflock/Cargo.toml"
mkdir -p "$ROOT/external"
if nice "$ROOT/tools/reflock/target/release/reflock" --jobs "$JOBS" --dormann "$DORMANN" \
    >"$ROOT/external/ladder-reflock.log" 2>&1; then
    tail -1 "$ROOT/external/ladder-reflock.log"
else
    grep -v ": identical" "$ROOT/external/ladder-reflock.log" | head -20
    failed=1
fi

if [ "$FAULTS" = 1 ]; then
    step "seeded faults"
    REFERENCE=$REFERENCE VECTORS=$VECTORS DORMANN=$DORMANN \
        nice python3 "$ROOT/scripts/seeded_faults.py" --jobs "$JOBS" || failed=1
fi

step "done"
if [ "$failed" = 0 ]; then echo "LADDER GREEN"; else echo "LADDER RED"; fi
exit "$failed"
