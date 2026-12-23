<!-- SPDX-License-Identifier: MIT -->
# Status

Every rung, its command, its count, and the commit and date it was measured. This
repository is the transcription tier (`x-rust`) of 6502-python. It was built from the
reference's `741419a`, now pinned as `828b619` (the same tree after that repository's
history rewrite of 2026-11-21).

Every count is fidelity: this core against the reference, or against the test programs the
reference passes. The hardware evidence is the reference's, and "matches the Python" is not
"matches the hardware". What each rung covers is in [validation.md](validation.md).

## Rungs

| Rung | Command | Count | Commit, date |
| --- | --- | --- | --- |
| fmt, clippy (rustup stable 1.99.1) | `cargo fmt --check`; `cargo clippy -- -D warnings` | clean | `c1d07d6`, 2026-12-02 |
| 1. Dormann's functional and decimal tests in lockstep, first 300,000 boundaries of each, both parts | `scripts/rung1.sh` | 4 of 4 scenarios, traces identical | `c1d07d6`, 2026-12-02 |
| 2. SingleStepTests `6502` on `Mos6502` and `nes6502` on the RP2A03 | `scripts/rung2.sh` | 2,560,000 passed on each part, 0 failed | `c1d07d6`, 2026-12-02 |
| 3. Dormann natively | `scripts/rung3.sh` | functional: trap at `$3469` after 30,646,177 instructions (the reference's count); decimal: trap at `$044B`, ERROR = 0 | `c1d07d6`, 2026-12-02 |
| 4. Interrupts, resets, JAM and DMA stalls in lockstep | `scripts/rung4.sh` | 11 of 11 scenarios, traces identical | `c1d07d6`, 2026-12-02 |
| 5. The frame carries a part that is not the NMOS 6502 | `scripts/rung5.sh` | 9 tests pass | `c1d07d6`, 2026-12-02 |
| Seeded faults | `scripts/seeded_faults.py` | 10 caught of 10 | `c1d07d6`, 2026-12-02 |
| The whole gate | `scripts/ladder.sh --faults` | green (rustc 1.99.1, PyPy 7.3.20, `JOBS=3`, 47 min on three shared CPUs) | `c1d07d6`, 2026-12-02 |

The two commits since `c1d07d6` (`17a4c92`, `3491eed`) add `scripts/ladder.sh` and
documents; `git diff c1d07d6 3491eed -- src tests` is empty.

## Quick checks, 2026-12-22

Not the ladder: three short runs at `3491eed` (rustc 1.93.1), to confirm the tree still
builds and passes what can be run in seconds.

| Check | Command | Count |
| --- | --- | --- |
| Tests | `cargo test --release` | 10 passed, 0 failed (rung 5's nine and the doc test) |
| Rung 3's binary | `target/release/dormann` on the two programs | functional: trap at `$3469` after 30,646,177 instructions; decimal: trap at `$044B` after 17,609,916 instructions, ERROR = 0 |
| Rung 2's binary, a sample | `target/release/sst VECTORS --limit 100` | 25,600 passed of 25,600 on each set |
| The README's example | built against this tree in a new crate | runs, assertions hold |

## The ladder again, 2026-12-22

`scripts/ladder.sh` (without `--faults`) on the change that names the reference as `828b619`
in `src/lib.rs`'s crate comment, the child of `a045e83`; nothing else in `src/` or `tests/`
has changed since `c1d07d6`. Green (rustc 1.99.1, PyPy 3.11, one job at a time, 9 minutes):
fmt and clippy clean; tests 9 and the doc test 1; rung 1, 4 of 4; rung 2, 2,560,000 passed on
each part, 0 failed; rung 3, the two traps of the table above; rung 4, 11 of 11; rung 5, 9.
The seeded faults were not rerun.

## Upstream and downstream

- 6502-python's main is six commits past `828b619` (to `e434b65`, 2026-12-07): licence
  headers, documents and a fetch script. Nothing in its `src/` changed behaviour, so there
  is nothing to transcribe.
- 6502-rust-fast forked at `1a7e134` and has merged up to the commit that wrote this line
  (2026-12-22). `scripts/ladder.sh` and the pages it words for itself (README, this one,
  provenance) stay its own at a merge.
- Boards pin this crate by revision: famicom-rust and famicom-rust-fast pin `71747eb`,
  whose `src/` is the same as today's except for the licence header lines.

## Owed

Nothing known.
