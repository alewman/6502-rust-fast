#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The fork's gate: every kept change passes all of it. In order, and stopping
# at the first step that fails:
#   the reference is at the commit scripts/fetch_6502python.sh names;
#   cargo fmt --check; cargo clippy --release --all-targets -D warnings;
#   cargo test --release (the digests of tests/digests.txt, rung 5, the doc test);
#   scripts/test_scripts.py and scripts/test_gate.py (these scripts can fail);
#   make_digests.py --check (tests/digests.txt is what the reference gives);
#   rung 1, Dormann in lockstep with 6502-python (300,000 boundaries, both parts);
#   rung 2, SingleStepTests 65x02 on both parts, every case (2,560,000 each);
#   rung 3, Dormann's functional and decimal tests natively;
#   rung 4, the interrupt, reset, JAM and DMA scenarios in lockstep with 6502-python;
#   rung 5, the frame carrying a toy part;
#   the lockstep against 6502-rust itself (tools/reflock): Dormann on both
#     parts, plain and stalled, to the traps; random programs and the NES-shaped
#     loop under random interrupts, stalls, resets and state round trips; every
#     bus access, the frame each callback sees, every boundary's state and cycles.
# --faults then runs scripts/seeded_faults.py, which must catch every fault.
#
# Everything is built with the rustup stable toolchain (as CI's
# dtolnay/rust-toolchain@stable), put first on PATH.
# Where things are (defaults: this checkout's external/, then the siblings
# 6502-rust and 6502-python):
#   REFERENCE  a 6502-python checkout at the pin, with a .venv (scripts/fetch_6502python.sh)
#   VECTORS    SingleStepTests' 65x02 corpus (6502/v1, nes6502/v1)
#   DORMANN    the Dormann binaries (bin_files/6502_functional_test.bin, 6502_decimal_test.bin)
# JOBS (default 4) runs that many at a time, under nice.
# SKIP_PYTHON=1 leaves out what needs the reference: its pin, the digests' check,
# rungs 1 and 4. The last line then says so: this is not the whole ladder.
# Usage: scripts/ladder.sh [--faults]
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
UP=$(dirname "$ROOT")
FAULTS=0
for arg in "$@"; do
    case $arg in
        --faults) FAULTS=1 ;;
        *) echo "usage: scripts/ladder.sh [--faults]" >&2; exit 2 ;;
    esac
done
began=$SECONDS
current="the start"
step() { current=$1; echo "== $1 ($((SECONDS - began)) s)"; }
trap 'status=$?; if [ "$status" != 0 ]; then echo "LADDER RED: $current failed (exit $status)"; fi' EXIT

STABLE_BIN="$(rustup run stable rustc --print sysroot)/bin"
export PATH="$STABLE_BIN:$PATH"
first() { for d in "$@"; do [ -e "$d" ] && { echo "$d"; return; }; done; echo "$1"; }
REFERENCE=${REFERENCE:-$(first "$ROOT/external/6502-python" "$UP/6502-rust/external/6502-python")}
VECTORS=${VECTORS:-$(first "$REFERENCE/tests/6502_test_vectors" "$UP/6502-python/tests/6502_test_vectors")}
DORMANN=${DORMANN:-$(first "$REFERENCE/tests/dormann/bin_files" "$UP/6502-python/tests/dormann/bin_files")}
DORMANN=${DORMANN%/bin_files}
PYTHON=$REFERENCE/.venv/bin/python
export JOBS=${JOBS:-4}
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-$JOBS} RUST_TEST_THREADS=${RUST_TEST_THREADS:-$JOBS}
SKIP_PYTHON=${SKIP_PYTHON:-0}

# ends_with TEXT COMMAND...: the command must exit 0 and its last line must begin with TEXT.
# Nothing goes through a file, so no earlier run's output can be read for this one's.
ends_with() {
    local want=$1 output status=0
    shift
    output=$(nice "$@") || status=$?
    echo "$output"
    [ "$status" = 0 ] || return "$status"
    if [[ $(tail -n 1 <<< "$output") != "$want"* ]]; then
        echo "the last line is not \"$want\"" >&2
        return 1
    fi
}

echo "commit $(git -C "$ROOT" rev-parse --short HEAD)$(git -C "$ROOT" diff --quiet HEAD -- src tests scripts tools bench conformance Cargo.toml Cargo.lock || echo ' (dirty)')," \
    "reference $(git -C "$REFERENCE" rev-parse --short HEAD 2>/dev/null || echo none)," \
    "vectors $VECTORS, dormann $DORMANN," \
    "$(rustc --version)"

if [ "$SKIP_PYTHON" != 1 ]; then
    step "the reference is at its pin"
    PIN=$(sed -n 's/^COMMIT=//p' "$ROOT/scripts/fetch_6502python.sh")
    if [ "$(git -C "$REFERENCE" rev-parse HEAD 2>/dev/null)" != "$PIN" ] || ! git -C "$REFERENCE" diff --quiet HEAD -- src; then
        echo "$REFERENCE is not a clean 6502-python at $PIN: run scripts/fetch_6502python.sh" >&2
        exit 2
    fi
fi

step "cargo fmt --check"
nice cargo fmt --manifest-path "$ROOT/Cargo.toml" --check

step "cargo clippy -D warnings"
nice cargo clippy -q --release --all-targets --manifest-path "$ROOT/Cargo.toml" -- -D warnings

step "cargo test --release"
nice cargo test -q --release --manifest-path "$ROOT/Cargo.toml"

step "test_scripts.py"
nice python3 "$ROOT/scripts/test_scripts.py"

step "test_gate.py"
nice python3 "$ROOT/scripts/test_gate.py"

if [ "$SKIP_PYTHON" != 1 ]; then
    step "make_digests.py --check"
    nice "$PYTHON" "$ROOT/scripts/make_digests.py" --check

    step "rung 1: Dormann in lockstep with 6502-python"
    ends_with "4 of 4 scenarios identical" "$ROOT/scripts/rung1.sh" "$DORMANN" "$PYTHON"
fi

step "rung 2: SingleStepTests"
nice "$ROOT/scripts/rung2.sh" "$VECTORS"

step "rung 3: Dormann natively"
nice "$ROOT/scripts/rung3.sh" "$DORMANN"

if [ "$SKIP_PYTHON" != 1 ]; then
    step "rung 4: interrupts, resets, JAM and DMA in lockstep with 6502-python"
    ends_with "11 of 11 scenarios identical" "$ROOT/scripts/rung4.sh" "$PYTHON"
fi

step "rung 5: the frame carries another part"
nice "$ROOT/scripts/rung5.sh"

step "lockstep against 6502-rust (tools/reflock)"
nice cargo build --release -q --manifest-path "$ROOT/tools/reflock/Cargo.toml"
ends_with "2108 of 2108 cases identical; " \
    "$ROOT/tools/reflock/target/release/reflock" --jobs "$JOBS" --dormann "$DORMANN"

if [ "$FAULTS" = 1 ]; then
    step "seeded faults"
    skip=()
    [ "$SKIP_PYTHON" != 1 ] || skip=(--no-python)
    REFERENCE=$REFERENCE VECTORS=$VECTORS DORMANN=$DORMANN \
        nice python3 "$ROOT/scripts/seeded_faults.py" --jobs "$JOBS" "${skip[@]}"
fi

step "done"
if [ "$SKIP_PYTHON" = 1 ]; then
    echo "LADDER NOT WHOLE (SKIP_PYTHON=1): the rest passed; NOT RUN: the reference's pin, make_digests.py --check, rung 1, rung 4"
else
    echo "LADDER GREEN"
fi
