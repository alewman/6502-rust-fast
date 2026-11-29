#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# A/B a base revision against the working tree under several code layouts.
#
# Two builds of the same source differ by a few per cent from where the linker
# puts the hot blocks alone (methodology, "Measure across code layouts"), so each
# side is built under each layout (RUSTFLAGS) and timed with scripts/ab.py
# (alternating runs on one pinned CPU, best of ROUNDS); a change counts only when
# it wins on every layout.
#
#   scripts/ab.sh [BASE_REV]   (default HEAD; 1a7e134 is 6502-rust main, the fork point)
#   env: ROUNDS (default 10), CPU (30), LAYOUTS ("default nf5 nf6"), WORKLOADS
#        ("functional decimal nes"), DORMANN (the Dormann binaries' folder)
#
# The base side is a worktree at BASE_REV (target/ab-base). Both sides build the
# working tree's bench (src/bin/bench.rs and bench/), so only the core differs.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
BASE=${1:-HEAD}
ROUNDS=${ROUNDS:-10}
CPU=${CPU:-30}
LAYOUTS=${LAYOUTS:-"default nf5 nf6"}
WORKLOADS=${WORKLOADS:-"functional decimal nes"}
export DORMANN=${DORMANN:-$(dirname "$ROOT")/6502-python/tests/dormann}
declare -A FLAGS=(
    [default]=""
    [nf5]="-C llvm-args=-align-all-nofallthru-blocks=5"
    [nf6]="-C llvm-args=-align-all-nofallthru-blocks=6"
)
rev=$(git -C "$ROOT" rev-parse --short "$BASE")
B="$ROOT/target/ab-base"
[ -d "$B" ] || git -C "$ROOT" worktree add -q --detach "$B" "$rev"
git -C "$B" checkout -q -f --detach "$rev"
mkdir -p "$B/src/bin" "$B/bench"
cp "$ROOT/src/bin/bench.rs" "$B/src/bin/bench.rs"
cp "$ROOT/bench/nes_program.rs" "$B/bench/nes_program.rs"
build() { # tree layout -> binary
    local tree=$1 layout=$2 target="$1/target/ab-$2"
    RUSTFLAGS="${FLAGS[$layout]}" CARGO_TARGET_DIR="$target" \
        nice cargo build -j 4 --release -q --manifest-path "$tree/Cargo.toml" --bin bench >&2 || return 1
    echo "$target/release/bench"
}
echo "base $rev against the working tree$(git -C "$ROOT" diff --quiet HEAD -- src || echo ' (dirty)'), cpu $CPU, load $(cut -d' ' -f1 /proc/loadavg)"
for layout in $LAYOUTS; do
    a=$(build "$B" "$layout") || { echo "base build failed" >&2; exit 1; }
    b=$(build "$ROOT" "$layout") || { echo "working-tree build failed" >&2; exit 1; }
    echo "== $layout"
    # shellcheck disable=SC2086
    python3 "$ROOT/scripts/ab.py" "$a" "$b" --rounds "$ROUNDS" --cpu "$CPU" $WORKLOADS
done
