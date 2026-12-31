<!-- SPDX-License-Identifier: MIT -->
# Status

Every rung, its command, its count, and the commit and date it was measured. This
repository is the transcription tier (`x-rust`) of 6502-python. It was built from the
reference's `741419a`, named `828b619` after that repository's history rewrite of
2026-11-21 (the same tree); `halted_address` is from `a55e10f`, the rule for a restored
`skipped_poll` from `8f97d97`, and the pin is now `5d594c2` (2026-12-30).

Every count is fidelity: this core against the reference, or against the test programs the
reference passes. The hardware evidence is the reference's, and "matches the Python" is not
"matches the hardware". What each rung covers is in [validation.md](validation.md).

## The reference's interrupt, polling and DMA-stall tests, ported, 2026-12-31

`src/` is unchanged. `tests/interrupt_polling.rs` (22 tests), `tests/interrupts.rs` (12) and
`tests/dma_stall.rs` (5) are 6502-python's `tests/test_interrupt_polling.py` (22),
`tests/test_interrupts.py` (13) and `tests/test_dma_stall.py` (5) on the real `Mos6502` core
(commit `e70e648`): every expected value is the one the Python test takes from the source it
names (NESdev "CPU interrupts", PM section 9.2, HM p. A-11, NMS pp. 47-55 and 83). One of the
40, `test_old_single_object_bus_gets_a_message_naming_the_new_form`, cannot be said through the
Rust `Bus` trait (both callbacks are required since the first commit; there is no single-object
form to refuse), and `tests/interrupts.rs` says so where it would sit. One Rust-side assertion
is hand-made, in `capture_and_restore_carry_a_skipped_poll`: `docs/cpu-state.md` says a state
whose `skipped_poll` is set takes nothing at the next boundary, and the captured states in the
Python test always mask the pending request in their `polled_*` fields, so only a hand-made
state makes `trace::next_boundary` show that rule.

Three planted faults joined `scripts/seeded_faults.py` (seventeen in all), one per new file,
each passing every rung (SingleStepTests sample, Dormann, lockstep scenarios) and the older
unit tests, and caught only by its new test: `next-boundary-ignores-skipped-poll` (by
`capture_and_restore_carry_a_skipped_poll`), `halted-query-false` (by
`jam_stops_the_cpu_until_reset_and_ignores_interrupts`; no earlier test read
`Mos6502::halted()`) and `dma-flag-set-by-core` (by `the_core_never_sets_it_itself`;
`dma_stalled` is the host's flag and not part of `CpuState`).

Gate `scripts/ladder.sh --faults` at `e70e648` (2026-12-31, WSL Ubuntu 24.04, rustc 1.100.1,
reference 6502-python `5d594c2` on PyPy 7.3.23, `JOBS=4`, 174 s): fmt and clippy clean;
`cargo test --release` 57 passed (digests 4, dma_stall 5, frame_part 12, halted_address 1,
interrupt_polling 22, interrupts 12, doc 1); `test_scripts.py` 8; `test_gate.py` 11; digests
current; rung 1 4 of 4; rung 2 2,560,000 passed on each set, 0 failed; rung 3 both success
traps; rung 4 11 of 11; rung 5 12 tests; seeded faults **17 caught, 0 missed** (the three new
ones by `cargo test`, the rungs before it passing).

## JOBS bounds the fault runner too, 2026-12-31

`src/` is unchanged. `scripts/seeded_faults.py` ran `lockstep.py` with its default of 8 at a time, `sst` with 8
threads and cargo with every processor, whatever `JOBS` said. It now has `--jobs` (default: `JOBS`, or 4) and passes
it to all of them; `scripts/ladder.sh` hands `JOBS` on, to cargo and to the tests' threads as well. No verdict rule
changed. `scripts/test_gate.py` (11 tests) runs `judge()` on stand-in programs: one that finds a difference is a
catch; one killed by a signal, one past its time limit, one out of memory and one that cannot read its input are
NOT JUDGED; and every check gets `--jobs`.

## The fault runner's verdicts and the two pending queries, 2026-12-30

`src/` is unchanged. `tests/frame_part.rs` has a test of `maskable_interrupt_pending` and
`non_maskable_interrupt_pending`: `cargo test` never called them, so a query that always said yes passed.
`scripts/make_digests.py` runs `JOBS` processes (default: every processor).

`scripts/seeded_faults.py` has 6502-rust-fast's rules: a check passes only with its whole count, and says no
only in its own words or by a panic in the core. Past its time limit, killed, a full disk, or tests left out
is NOT JUDGED; a fault that does not compile, or whose text is not there once, BREAKS. `scripts/test_gate.py` (new; in the ladder and
CI) holds the rules with stand-ins.

Run: fmt and clippy clean; `cargo test --release` 18 passed (frame_part 12); `test_scripts.py` 8; `test_gate.py` 9;
the digests current. The runner on seven changes, two of them from its list: `brk-polls`, `halted-address-never-set` and
one wrong answer in each query were caught, the last three by `cargo test`; a type error and an absent text BREAK; a changed
comment is MISSED, as it must be. NOT RUN: `scripts/ladder.sh --faults`, so the whole list on the new runner.

## A restored `skipped_poll`, 2026-12-30

6502-python `8f97d97` and `6e038b2`, carried; the pin moves from `e309030` to `5d594c2`. A state with
`skipped_poll` set whose `polled_*` fields do not mention a pending request took that request at the
next boundary; its `docs/cpu-state.md` says that boundary takes nothing. Only a hand-made state is
like that: the core captures `Some(false)` for what is pending, so no run from a captured state
changes. `clear_non_maskable_interrupt`'s comment now says when it comes too late; its code is as it was.

Two tests in `tests/frame_part.rs`: all 432 states of the request and poll fields (it failed before the
change), and an NMI cleared in the last cycle, the cycle before and between steps (it passed before
too). The 512 opcode digests move, because one restored state in four has `skipped_poll` set. With it
held false in the generator, `e309030` and `5d594c2` give the same file; the eleven scenarios' digests
do not move.

Run at `0c3ec20` (rustc stable, CPython 3.14.4): fmt and clippy clean; `cargo test --release` 17 passed
(digests 4, frame_part 11, halted_address 1, doc test 1); `test_scripts.py` 8; the digests current; rung
4, 11 of 11; rung 5, 11 tests; `seeded_faults.py --only skipped-poll-ignored`: the two controls pass
and the fault is caught by `cargo test`. NOT RUN here: rungs 1 to 3 in full and the other
thirteen faults (`scripts/ladder.sh --faults`).

## halted_address, 2026-12-29

Transcribed from 6502-python `a55e10f` (pin moved to `e309030`): `Frame::halted_address` is the
corrected address of the first read of a page-crossing indexed access (abs,X; abs,Y; (zp),Y)
while that read is made, `None` otherwise; `MOS6502.halted_address` in the reference, here in
`Frame` because a bus callback reaches the CPU only through the frame (the reason `dma_stalled`
is there). `core.rs`'s `indexed` sets it before the read and clears it after it. Every bus
cycle is unchanged. `tests/halted_address.rs` is the reference's `tests/test_halted_address.py`
over the 244 opcodes that do not stop the CPU. Three seeded faults added:
`halted-address-never-set`, `halted-address-not-cleared`, `halted-address-uncorrected`;
`scripts/seeded_faults.py` copies `tests/` into the fault tree and runs `cargo test` as its
last check, because only the unit test reads the field.

Gate `scripts/ladder.sh --faults` at `12f1bee` (2026-12-29, WSL Ubuntu 24.04, rustc 1.100.1,
reference 6502-python `e309030`, `JOBS=4`, 317 s): fmt and clippy clean; `cargo test --release`
9 + 1 + 1 (frame_part, halted_address, doc test); rung 1 4 of 4; rung 2 2,560,000 passed on
each part, 0 failed; rung 3 the two traps of the table; rung 4 11 of 11; rung 5 9 tests;
seeded faults **13 caught, 0 missed** (the three new ones by `cargo test`; the ten of the table
above by lockstep scenarios / SingleStepTests as before).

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

## `cargo test` with nothing fetched, 2026-12-30

Until now `cargo test` ran one opcode of the 256 (INX, in the doc test): of 185 random one-token
faults in `src/*.rs` that compiled, it caught 5. `tests/digests.rs` adds 1,000 seeded cases of
every opcode on each part (two steps, with requests, stretched reads, restored states and host
calls between steps) and rung 4's eleven scenarios, against digests that
`scripts/make_digests.py` takes from 6502-python at `828b619`. On a second list, drawn after the
tests were written: **214 of 214** that compiled, the unchanged control passing; and all ten of
`seeded_faults.py`'s. `cargo test --release`: 14 passed (4 of them new), 2 seconds (rustc 1.100.1).
`src/bin/` was not sampled. The ladder and CI check that the digests are current.

The digests were taken at the older pin `828b619` and again at `e309030`: the same file,
byte for byte (sha256 `1d9e0bed...`). At `5d594c2` they are another file (`f44fb2dc...`; the first
section says why).

`scripts/seeded_faults.py` counted any exit but 0 as a catch, so an empty corpus "caught" every
fault. It now runs the unchanged source and a changed comment first, and tells a verdict from a
time limit, a kill, missing input (NOT JUDGED) and a fault that does not build (BREAKS).
`scripts/ladder.sh` now refuses a reference that is not at the pin.

## The rung scripts, 2026-12-30

Three gates could pass with nothing checked, and no longer do; `scripts/test_scripts.py` (no
network, no build) holds each. `lockstep.py` compared an earlier run's trace when the program
wrote none, and called two empty traces identical; it now deletes old traces first and wants
one boundary a step from both sides. `rung2.sh` passed on a corpus of empty files; it now wants
all 2,560,000 cases a set, or 256 times `LIMIT`. Rungs 1, 3 and 4 name the fetch script when
what they need is missing. No published count changes: rung 1, 4 of 4; rung 3, the same two
traps; rung 4, 11 of 11 (rustc 1.100.1, CPython 3.13.18). Rung 2 was not run (its corpus was not
fetched).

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

- The pin is `5d594c2` (2026-12-30), carried here the same day. Before it `e309030` (2026-12-28): the licence headers, documents and a fetch
  script since `e434b65`, and `halted_address` (`a55e10f`), carried here on 2026-12-29.
- 6502-rust-fast forked at `1a7e134` and has merged up to the commit that wrote this line
  (2026-12-22). `scripts/ladder.sh` and the pages it words for itself (README, this one,
  provenance) stay its own at a merge.
- Boards pin this crate by revision: famicom-rust and famicom-rust-fast pin `71747eb`,
  whose `src/` is the same as today's except for the licence header lines.

## Owed

Nothing known.
