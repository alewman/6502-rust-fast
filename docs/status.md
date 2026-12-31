<!-- SPDX-License-Identifier: MIT -->
# Status and build record

What was measured, with the command, the count, the commit and the date. This repository is
the fast tier (`x-rust-fast`) of 6502-rust. Every identity count below is fidelity to
6502-rust and 6502-python; none is evidence about the chip. What the fork changes and what
its gate compares is in [fast.md](fast.md).

## The reference's interrupt-polling, interrupt and DMA-stall tests, merged, 2026-12-31

6502-rust main `3199adc` is merged into the fork's main `91a3cb3` (merge commit `0641fd0`). Its
`tests/interrupt_polling.rs` (22 tests), `tests/interrupts.rs` (12) and `tests/dma_stall.rs` (5)
are 6502-python's `tests/test_interrupt_polling.py` (22), `tests/test_interrupts.py` (13) and
`tests/test_dma_stall.py` (5) on the real `Mos6502` core, 6502-rust's `e70e648` byte for byte.
One of the 40, `test_old_single_object_bus_gets_a_message_naming_the_new_form`, cannot be said
through the Rust `Bus` trait (both callbacks are required since the first commit; there is no
single-object form to refuse), and `tests/interrupts.rs` says so where it would sit. One
Rust-side assertion is hand-made, in `capture_and_restore_carry_a_skipped_poll`
(`docs/cpu-state.md`: a state whose `skipped_poll` is set takes nothing at the next boundary;
every captured state masks the pending request in its `polled_*` fields). `src/` is unchanged:
the fork's two attributes are still the only difference from 6502-rust's.

Three planted faults joined `scripts/seeded_faults.py` (17 -> 20), carried to the fork's text:
`next-boundary-ignores-skipped-poll` (trace.rs), `halted-query-false` (cpu.rs) and
`dma-flag-set-by-core` (undocumented.rs). From 6502-rust's `94e3d8c`, the tests check passes
`-- --test-threads JOBS` and `scripts/ladder.sh` sets `RUST_TEST_THREADS`; the fork's runner
already bounded every check and build by JOBS. The fork's README, status, provenance, ladder,
fault runner and gate tests are kept; 6502-rust's page `docs/validation.md` came over by merge.

Gate `scripts/ladder.sh --faults` at `0641fd0` (2026-12-31, WSL Ubuntu 24.04, rustc 1.100.1,
reference 6502-python `5d594c2` clean on PyPy 7.3.23, `JOBS=4`, 341 s): fmt and clippy clean;
`cargo test --release` 57 passed (digests 4, dma_stall 5, frame_part 12, halted_address 1,
interrupt_polling 22, interrupts 12, doc 1); `test_scripts.py` 8; `test_gate.py` 12; digests
current; rung 1 4 of 4; rung 2 2,560,000 passed on each set, 0 failed; rung 3 both success
traps (functional `$3469` after 30,646,177 instructions; decimal `$044B`, ERROR = 0); rung 4
11 of 11; rung 5 12 tests; `tools/reflock` 2,108 of 2,108 cases identical (270,042,692
boundaries, 945,885,545 bus accesses, 913,916 state round trips); seeded faults **20 caught,
0 MISSED, 0 NOT JUDGED, 0 BREAKS**. The unchanged source and the comment-only fault passed
every check. `skipped-poll-ignored`, the three `halted-address-*` and
`next-boundary-ignores-skipped-poll` were caught by `tests` alone; `halted-query-false` and
`dma-flag-set-by-core` by `reflock` and `tests`; `decimal-z-from-bcd` by `reflock`, `sst`,
`dormann` and `tests`; `extra-kept` by `reflock`, `sst`, `rung4` and `tests`; the other eleven
by `reflock`, `rung4` and `tests`.

## The two pending queries, and tests left out, 2026-12-30

6502-rust is merged up to `17bef17`; `src/` is unchanged by it. `cargo test` now calls
`maskable_interrupt_pending` and `non_maskable_interrupt_pending` (the last row of the table under "Digests and a
stricter gate" below). In `scripts/seeded_faults.py` the tests check no longer passes when no test ran or one was
ignored; `scripts/test_gate.py` holds that. The other verdict rules went from here to 6502-rust.

Run: fmt and clippy clean; `cargo test --release` 18 passed (frame_part 12); `test_scripts.py` 8; `test_gate.py` 12;
the digests current. NOT RUN: `scripts/ladder.sh --faults`.

## A restored `skipped_poll`, 2026-12-30

6502-rust is merged up to `c021e4d` (6502-python `8f97d97` and `6e038b2`; the pin is `5d594c2`): a
hand-made state with `skipped_poll` set takes nothing at the next boundary, whatever is requested. No
state the core captures is like that. `src/frame.rs`, `tests/digests.txt` and `tests/frame_part.rs` are
6502-rust's, byte for byte.

Run on the merged tree (reference `5d594c2`, CPython 3.14.4): fmt and clippy clean; `cargo test
--release` 17 passed (digests 4, frame_part 11, halted_address 1, doc test 1); `test_scripts.py` 8,
`test_gate.py` 11; the digests current; rung 4, 11 of 11; rung 5, 11 tests. `seeded_faults.py --only
skipped-poll-ignored`: the unchanged source and the changed comment pass every check, `tools/reflock`'s
2,108 cases among them; the fault is caught by `cargo test` alone (`tools/reflock` restores only
captured states). NOT RUN: `scripts/ladder.sh` and the other sixteen faults.

**Speed, for information.** The mend is for correctness and stays whatever it costs: `boundary_interrupt`
has one more test, when the last step left something polled. One run of `CPU=0 scripts/ab.sh e0c4f05` at `dd46450`
(10 rounds; the machine shared, load 39.5 at the start and 37.7 at the end, CPU 0 not free). A is `e0c4f05`, B this tree;
above 1 is faster:

| Layout | overall | functional | decimal | nes |
| --- | ---: | ---: | ---: | ---: |
| default | x1.000 | x1.057 | x1.034 | x0.914 |
| 32-byte blocks (`nf5`) | x0.913 | x0.915 | x0.901 | x0.924 |
| 64-byte blocks (`nf6`) | x1.000 | x1.001 | x1.000 | x1.000 |

Slower by 9% on one layout and level on two. No A/A run was made, so whether the 9% is the change, the layout
or the other work on the machine is not known; a quiet machine would have to say.

## Digests and a stricter gate, 2026-12-30

6502-rust was merged up to `15c22e9`. `src/` was unchanged, so nothing was timed. `tests/digests.rs`,
`tests/digests.txt` (byte for byte 6502-rust's), `scripts/make_digests.py` and
`scripts/test_scripts.py` came over. `cargo test --release` with nothing fetched is now 15 of 15
(digests 4, frame_part 9, halted_address 1, doc test 1).

The ladder now stops at the first step that fails, refuses a reference that is not at the pin,
checks the digests against it, and wants each program's whole count in this run's own output (the
side-by-side run with 6502-rust used to be believed on its exit code). With `SKIP_PYTHON=1` the last
line says what was NOT RUN. `scripts/seeded_faults.py` used to count any exit but 0 as a catch; it
now judges as [fast.md](fast.md) says. `scripts/test_gate.py` holds both.

Gate `scripts/ladder.sh --faults` at `8ec92ae` (2026-12-30, i9-13900K, shared, load about 60;
rustc 1.99.1, reference 6502-python `e309030`, `JOBS=3`; 437 s, then 1,675 s of faults): green.
fmt and clippy clean; the tests above; `test_scripts.py` 8 and `test_gate.py` 11; the digests
current; rung 1 4 of 4; rung 2 2,560,000 passed on each part, 0 failed; rung 3 the two traps of
the table; rung 4 11 of 11; rung 5 9 tests; `tools/reflock` 2,108 of 2,108 cases identical
(270,042,692 boundaries, 945,885,545 bus accesses, 913,916 state round trips). Seeded faults: the
unchanged source and the changed comment passed every check; **16 caught, 0 MISSED, 0 NOT JUDGED,
0 BREAKS**. `tools/reflock` and `cargo test` each see the first thirteen, `cargo test` alone the
three of `halted_address`.

**Random faults, `cargo test` alone.** One place in `src/*.rs` (not `src/bin/`) changed at a
time: an operator, a number, a flag's name, or a statement left out; drawn with seed 20261230 by
a script that is not kept here. Of the 107 drawn, 7 did not compile. Of the 100 that did,
`cargo test --release` noticed **90**; the unchanged source passed. The 10 it missed, all in lines
6502-rust has too:

| Where | Change | Can a host see it? |
| --- | --- | --- |
| `control.rs:162` | `B \| U` to `B ^ U` | no: the same number |
| `loads.rs:51`, `loads.rs:72`, `shifts.rs:39` | an `\|` to `^` between bits that never overlap | no: the same number |
| `undocumented.rs:30` | SLO does not clear N before setting it | no: whenever the shift set N, the result has N too |
| `undocumented.rs:123` | ARR's mask `0xF0` to `0xF1` | no: both sides hold the same bit 0 |
| `control.rs:296` | an interrupt entry does not force P's bit 5 | no, unless the host itself wrote a P with bit 5 clear |
| `control.rs:54` | `stalled` not cleared after a branch's stalled read | only by reading the public field `Frame::stalled`; `tools/reflock` catches it |
| `frame.rs:284` | `restore_state` leaves `deferred` | only by reading the public field `Frame::deferred` before the next step; `tools/reflock` misses it |
| `frame.rs:185` | `maskable_interrupt_pending()` always true | **yes**: no test in `cargo test` calls it; `tools/reflock` catches it |

A test of the two pending queries holds for 6502-rust as well, so it was written there and merged
here later the same day.

## halted_address, 2026-12-29

Transcribed from 6502-python `a55e10f` (pin moved to `e309030`), as in 6502-rust:
`Frame::halted_address` is the corrected address of the first read of a page-crossing indexed
access (abs,X; abs,Y; (zp),Y) while that read is made, `None` otherwise;
`MOS6502.halted_address` in the reference, here in `Frame` because a bus callback reaches the
CPU only through the frame (the reason `dma_stalled` is there). `core.rs`'s `indexed` sets it
before the read and clears it after it. Every bus cycle is unchanged. `tests/halted_address.rs`
is the reference's `tests/test_halted_address.py` over the 244 opcodes that do not stop the
CPU. `tools/reflock` compares every public field of the frame except `halted_address`, because
its reference pin `1a7e134` predates the field; the unit test holds that field. Three seeded
faults added: `halted-address-never-set`, `halted-address-not-cleared`,
`halted-address-uncorrected`; `scripts/seeded_faults.py` copies `tests/` into the fault tree
and runs `cargo test` as its last check, because only the unit test reads the field.

Gate `scripts/ladder.sh --faults` at `cb36d0c` (2026-12-29, WSL Ubuntu 24.04, rustc 1.100.1,
reference 6502-python `e309030`, `JOBS=4`, 521 s): fmt and clippy clean;
`cargo test --release` 9 + 1 + 1 (frame_part, halted_address, doc test); rung 1 4 of 4; rung 2
2,560,000 passed on each part, 0 failed; rung 3 the two traps of the table; rung 4 11 of 11;
`tools/reflock` 2,108 of 2,108 cases identical (270,042,692 boundaries, 945,885,545 bus
accesses, 913,916 state round trips, the numbers of the record above); seeded faults **16
caught, 0 missed** (the ten of 6502-rust and the fork's three as above; the three new ones by
`cargo test`).

Speed of the field (`scripts/ab.sh d4885e4`, the three layouts default / nf5 / nf6, 10 rounds
of alternating runs, CPU 0, the box quiet; A base `d4885e4`, B this branch's code `cb36d0c`;
the scratch clone's `ab.py` call had to put the options before the two binaries because Python
3.12.3's argparse refused the workloads after them):

| Layout | overall | functional | decimal | nes |
| --- | ---: | ---: | ---: | ---: |
| default | x1.014 | x0.995 | x0.962 | x1.089 |
| 32-byte blocks (`nf5`) | x0.987 | x0.984 | x0.892 | x1.097 |
| 64-byte blocks (`nf6`) | x0.997 | x1.030 | x0.897 | x1.073 |

A second clean repeat: default x0.998 (0.983, 0.917, 1.103), nf5 x1.011 (1.004, 0.942, 1.094),
nf6 x0.970 (0.981, 0.864, 1.077). Other repeats had cells where both sides ran several times
slower (host contention during a layout) and are not used. Per workload `decimal` is slower in
every run (x0.86-0.96) and `nes` faster in every clean run (x1.07-1.10), `functional` flat
(x0.94-1.05). A diagnostic build of `cb36d0c` with the two stores removed (the field present,
`indexed` as in the parent) gave overall x0.992 with the same pattern (functional x0.941,
decimal x0.945, nes x1.099): the per-workload swing is the field's change to `Frame`'s layout
and size, not the stores. Overall stays at 1.0 within the run-to-run spread, so the plain
field is kept; the address is not worked out on demand, which would have changed the public
field `Frame::halted_address` that the API is promised to share.

## As of 2026-12-22

- The whole gate was rerun on 2026-12-22 on the merge of 6502-rust `d519125`
  (`scripts/ladder.sh --faults`, reference 6502-python `828b619`): format and clippy clean,
  every count in the table below the same, and 13 of 13 seeded faults caught. The timings
  below were measured at `6014994` and have not been rerun since. From `6014994` to the merge,
  `src/`, `tools/` and `tests/` changed only by licence header lines (merged from 6502-rust
  `c1d07d6`), by `cargo fmt` on `src/bin/bench.rs` and by that one word of a comment.
- Quick checks at `c89a11a` on 2026-12-22 (rustc 1.93.1), not the gate: `cargo test
  --release` 9 of 9 and the doc test 1 of 1; `target/release/dormann` functional trap at
  $3469 after 30,646,177 instructions, decimal trap at $044B with ERROR = 0; the README's
  example built against this tree in a new crate, assertions hold.
- famicom-rust-turbo pins this fork by git revision (`c89a11a`), and has pinned it since
  2026-11-28.
- 6502-rust is merged up to `d519125` (2026-12-22): one word of `src/lib.rs`'s comment and
  documents. The merge brought `17a4c92`'s `scripts/ladder.sh`, which collides with this
  fork's: the fork's is kept, and has taken in the three things only the parent's did (the
  format check, clippy, and `--faults`). README, this page and provenance also stay the fork's.

## The record of 2026-11-28

All runs below were on 2026-11-28, on the Linux machine (i9-13900K, shared, load 6 to 10),
rustc 1.93.1, PyPy 7.3.20. Speed was timed on P-core CPU 12 (and CPUs 10 and 12 for turbo's
PPU worker).

## The gate (`scripts/ladder.sh`, JOBS=6, about 50 s), at `6014994`

| Step | Command | Count |
| --- | --- | --- |
| rung 5 and the doc tests | `cargo test --release` | 9 of 9 and 1 of 1 |
| rung 2, SingleStepTests 65x02 | `target/release/sst VECTORS` | 6502: 2,560,000 passed, 0 failed; nes6502: 2,560,000 passed, 0 failed |
| rung 3, Dormann natively | `target/release/dormann` | functional: trap at $3469 after 30,646,177 instructions; decimal: trap at $044B, ERROR = 0 |
| rung 1, Dormann in lockstep with 6502-python (741419a, 300,000 boundaries, both parts) | `scripts/rung1.sh` | 4 of 4 identical |
| rung 4, the interrupt, reset, JAM and DMA scenarios with 6502-python | `scripts/rung4.sh` | 11 of 11 identical |
| lockstep against 6502-rust `1a7e134` | `tools/reflock` | 2,108 of 2,108 cases identical: 270,042,692 boundaries (3,104,828 NMIs, 894,771 IRQs, 248,516 resets, 9,541,004 JAM cycles), 945,885,545 bus accesses, 913,916 state round trips |

The ladder was green on every kept commit (`8a9637f`, `eb21ce1`, `47e2a79`, `6014994`).

## Seeded faults (`scripts/seeded_faults.py`)

Each fault is built in a fresh copy (new timestamps) and run through every check: reflock,
the SingleStepTests sample (100 cases an opcode), Dormann, and rung 4. 6502-rust's ten were run
at `8a9637f`, and all ten were caught by reflock, nine of them also by rung 4 and
`decimal-z-from-bcd` by SST and Dormann. The fork's own faults are in the functions it
changed: `halted-no-read` (reflock, rung 4), `extra-kept` (reflock, SST, rung 4) and
`irq-entry-b-set` (reflock, rung 4). Five faults in the one-level dispatch, since removed, were
each caught too (all by reflock and SST).
The whole list at `6014994`: **13 caught, 0 missed (of 13)**. reflock catches all 13 by
itself.

## Speed

### The core's bench (`scripts/ab.sh`, alternating best of 10, three layouts)

`src/bin/bench.rs` has three workloads: Dormann's functional and decimal tests on `Mos6502`
with a plain RAM bus, and `nes`, an RP2A03 running an NES-shaped frame loop. That loop takes an
NMI every 29,781 cycles and an IRQ every 7,457 cycles, which its handler acknowledges, and a
two-cycle stall on every 97th read. 6502-rust (the fork point `8a9637f`, whose `src/` is
`1a7e134`'s) against `6014994`:

| Layout | functional | decimal | nes | overall |
| --- | --- | --- | --- | --- |
| default | 0.1210 to 0.1050 s, x1.152 | x1.113 | 0.1300 to 0.1146 s, x1.134 | **x1.133** |
| nf5 (32-byte) | x1.263 | x1.263 | x1.107 | **x1.208** |
| nf6 (64-byte) | x1.129 | x1.133 | x1.164 | **x1.142** |

Ablations at `6014994` (each change taken out, against the tree):

- without the cold sequences: overall x0.916, x0.895, x0.871 (nes x0.889, x0.873, x0.925);
- without the `#[inline]` helpers: overall x0.996, x0.983, x0.972 (nes x0.893, x0.923, x0.958).

Each pays on every layout. An A/A of two builds of the same source at different paths gives
x0.959 to x1.011 a workload, which is the noise floor.

### famicom-rust-turbo with the core swapped in

turbo `7796952` was cloned into a scratch directory, never its working tree. A is the clone as
it is (6502-rust `71747eb` by git). B is the same clone with the one-line switch to this fork.
The bench is `famicom-bench` on Super Tilt Bro, play-nes's copy (`games/Super Tilt Bro.nes`,
check 25C63A23 at 600 frames, as the 3DS runs record), 3,000 frames, alternating best of 10,
each layout built for both sides. The check was the same in every run (E829E67D).

| Mode | default | nf5 | nf6 |
| --- | --- | --- | --- |
| one thread, frames/s A to B | 1,372.0 to 1,392.3, x1.015 | 1,375.6 to 1,343.2, x0.976 | 1,390.3 to 1,392.2, x1.001 |
| PPU worker on a second core (`--features threads`, `FAMICOM_TURBO_THREADS=1`, CPUs 10 and 12; the main thread's CPU time) | 1,691.2 to 1,667.1, x0.986 | 1,682.7 to 1,669.6, x0.992 | 1,737.2 to 1,739.2, x1.001 |

**Verdict on the desktop: no measurable change in turbo.** The results fall within ±2.5% with no
consistent sign, and two layouts are slower. By the family's rule the fork has not paid for
turbo on x86. On the New 3DS it gains about 1% (below).

Single thread, A at the default layout: 1,372 frames/s here. The desktop profile (turbo's
`famicom-profile`, 6,000 frames) puts the core's own time (`step`, `execute`, the dispatch, the
bus wrapper) at about 6 to 8% self. Even a core twice as fast would be at this bench's noise
floor.

## The New 3DS target (armv6k-nintendo-3ds)

- **Not built here.** This machine has no 3DS toolchain: no devkitARM, no `rust-src` for
  `-Zbuild-std` (the rustup nightly is 1.78 with x86_64 std only), and no 32-bit ARM target
  installed (stable has aarch64 and wasm32 only). A build needs the setup of the second machine,
  where famicom-3ds is built.
- **By inspection** (`src/` except `trace.rs`, which is tooling turbo does not call): no `u64`
  or `i64`, no division or remainder, no floats, no atomics. Cycles are `u32`. ADC and SBC use
  `u32` and `i32` adds. The decimal paths use compares and adds.
- **Dispatch stays table-driven and compact.** The core's code in turbo's x86 `famicom-bench`
  is 9,800 bytes, against 9,431 at 6502-rust. The one-level dispatch, which would have been
  17,344, was removed (docs/not-kept.md).
- **Built for the device on the second machine** (2026-11-28): famicom-3ds against turbo `5b29353`
  with the one-line switch, no errors.

### Measured on the New 3DS (2026-11-28, runs made on the second machine, MEASURED there, not here)

turbo `5b29353` both ways, one build after the other on the same device; every check equal
in both (Super Tilt Bro's trace identical):

| frames/s | 6502-rust | 6502-rust-fast | gain |
| --- | ---: | ---: | ---: |
| Super Tilt Bro, one thread | 32.12 | 32.52 | +1.2% |
| Super Tilt Bro, threaded | 50.19 | 50.80 | +1.2% |
| SMB (NROM), one thread | 35.34 | 35.52 | +0.5% |
| SMB, threaded | 53.43 | 54.03 | +1.1% |
| SMB3 (MMC3), one thread | 10.16 | 10.32 | +1.6% |
| SMB3, a second run | 10.18 | 10.28 | +1.0% |

**Verdict on the target: a small, consistent gain, about 1%** (six of six rows positive,
against a run-to-run spread of about ±0.5% in the earlier runs there). It pays on the real
target where it did not on x86, as the in-order ARM11 was expected to feel the shorter
boundary more. The core is a small share of the CPU thread's time there too: the board's
bus code is the larger one. famicom-rust-turbo adopted it
the same day, once the fork had a remote for the Cargo line ("As of 2026-12-22", above).
