<!-- SPDX-License-Identifier: MIT -->
# Validation

> In 6502-rust-fast this is 6502-rust's page, arrived by merge: "this crate" is 6502-rust, and
> its gate and seeded faults are that repository's. The fork's own gate, which runs the same five
> rungs and more, is in [fast.md](fast.md), and its counts in [status.md](status.md).

What this crate is checked against and what each check proves. The counts, with their
commands, commits and dates, are in [status.md](status.md). This text was the README's
"Certification" section until 2026-12-22.

Every check here is of **fidelity**: this crate against 6502-python, or against the same
test programs 6502-python passes. None is evidence about the chip. The hardware evidence, and
its limits, are the reference's (6502-python `docs/validation.md`: no oracle there was
captured from a chip).

## Pinned versions

| What | Version |
| --- | --- |
| 6502-python (the reference) | `5d594c2` (2026-12-30), which `scripts/fetch_6502python.sh` checks out. The crate was transcribed from `741419a` (the merge of PR #9: tooling hooks; with the DMA and stall hooks of PR #7; named `828b619` since the reference's history rewrite of 2026-11-21, the same tree); `halted_address` is from `a55e10f`, 2026-12-28, and the rule for a restored `skipped_poll` from `8f97d97`, 2026-12-30. a2600-python pins an earlier revision (tag `a2600-rust-pin-1`) |
| Trace schema | version 1 (6502-python `docs/trace-schema.md`) |
| SingleStepTests 65x02 | revision `2f6980a2d95757486c7bee24355c360e40e2a224` |
| Klaus Dormann's tests | functional `6502_functional_test.bin` SHA-256 `fa12bfc7…01953fd`; decimal (amb5l's ca65 port, assembled with cc65 2.19) SHA-256 `b179ca4c…6ca43f` |

## The rungs

Each rung is reproduced with the script named. A "boundary" is one `step()`: an instruction,
a reset or an interrupt entry. "In lockstep" means both cores run the same scenario and
write a trace (boundary kind, cycles, every bus access in order, and all of `CPUState`), and
the reference's own `first_trace_divergence` compares the two.

| Rung | What | Result | Script |
| --- | --- | --- | --- |
| 1 | Dormann's functional and decimal tests in lockstep with the reference, first 300,000 boundaries of each, on both parts, every bus access compared | 4 of 4 scenarios `traces are identical` | `rung1.sh` |
| 2 | SingleStepTests: "6502" on `Mos6502`, "nes6502" on the RP2A03: registers, P (B excluded, as the reference does), RAM, cycles and every bus cycle | `6502: 2560000 passed, 0 failed`; `nes6502: 2560000 passed, 0 failed` | `rung2.sh` |
| 3 | Dormann natively | functional: trap at `$3469` after 30,646,177 instructions (the reference's count); decimal: trap at `$044B`, ERROR = 0 | `rung3.sh` |
| 4 | Interrupts, resets, JAM and DMA stalls in lockstep: the hand-assembled interrupt workout under seeded random IRQ/NMI requests between steps and inside bus cycles (two changes in one cycle included), stalled reads with requests in their halted cycles, resets; JAM then reset; SHA/SHX/SHY/TAS with cycle N stretched | 11 of 11 scenarios `traces are identical` (one workout: 1,353 IRQs, 706 NMIs, 11 resets in 20,000 boundaries) | `rung4.sh` |
| 5 | The frame carries a part that is not the NMOS 6502 | 12 tests pass | `rung5.sh` |

`tests/halted_address.rs` (part of `cargo test`, not a rung) is the reference's
`tests/test_halted_address.py` over all 244 opcodes that do not stop the CPU: the first read
of a page-crossing indexed access (64 abs,X/abs,Y and 16 (zp),Y opcodes) carries the
corrected address in `Frame::halted_address` for the length of that read (access 4, or 5 for
(zp),Y), every other read carries `None`, a read that crosses no page carries its own
address, and nothing is left behind after the step. `MOS6502.halted_address` in the
reference; here it lives in `Frame` because a bus callback reaches the CPU only through the
frame (the reason `dma_stalled` is there too).

`tests/interrupt_polling.rs` (22 tests), `tests/interrupts.rs` (12 tests) and `tests/dma_stall.rs`
(5 tests) are the reference's `tests/test_interrupt_polling.py` (22 tests),
`tests/test_interrupts.py` (13) and `tests/test_dma_stall.py` (5), ported to the real `Mos6502`
core (2026-12-31): when an interrupt raised from a bus callback is polled in every cycle of
fifteen instruction shapes, the two branch polling points and stalled reads; reset, IRQ, NMI,
BRK and JAM cycle by cycle; and SHA, SHX, SHY and TAS under a DMA-stretched cycle. One of the 40,
`test_old_single_object_bus_gets_a_message_naming_the_new_form`, cannot be said through the Rust
interface: the `Bus` trait has required both `read` and `write` since the first commit, so there
is no single-object form to refuse and a missing method is a compile error, not a Python
`TypeError`; `tests/interrupts.rs` says so where it would sit.

`cargo test` also compares digests: 1,000 seeded cases of every opcode on each part and rung 4's
scenarios, against what 6502-python gave when `scripts/make_digests.py` wrote
`tests/digests.txt`. It needs nothing fetched. It says which opcode differs, not how; rungs 2
and 4 say how.

What the rungs do not cover: rung 1 stops at 300,000 boundaries of each program (rung 3 runs
them to the end, but in Rust alone, judged by the programs' own success traps); rung 2 runs
one instruction a case with no interrupts; rung 4's scenarios are the eleven in
`conformance/scenarios/`, not every interrupt timing there is.

## Seeded faults

`scripts/seeded_faults.py`: one-line faults in the poll, the branch's poll, the stall hooks,
CLI's delay, NMI hijacking, BRK's skipped poll, the DMA AND and decimal flags, the
`halted_address` field and a restored state's `skipped_poll`; and (2026-12-31) one per group of
the tests carried from the reference's interrupt-polling, interrupts and DMA-stall tests, each
caught only by its new test: `next-boundary-ignores-skipped-poll` (`tests/interrupt_polling.rs`,
a hand-made state: docs/cpu-state.md), `halted-query-false` (`tests/interrupts.rs`, the
`Mos6502::halted()` query no earlier test read) and `dma-flag-set-by-core`
(`tests/dma_stall.rs`; `dma_stalled` is the host's flag and not in `CpuState`). All seventeen
are caught, 0 missed. In the 2026-12-02 run nine of the ten were caught only by the lockstep
scenarios (SingleStepTests runs one instruction with no interrupts); the first run missed one (a
request changed twice in one cycle), and rung 4 now makes such pairs.

## The gate and CI

`scripts/ladder.sh` is the gate for every kept change: fmt, clippy `-D warnings` and
`cargo test --release` on the rustup stable toolchain, then rungs 1 to 5, stopping at the
first failure; `--faults` adds the seeded faults.

CI (`.github/workflows/ci.yml`) runs `cargo fmt --check`, `cargo clippy -D warnings` and
`cargo test` (rung 5), and rungs 1, 3 and 4 with rung 2 on a sample of 100 cases an opcode,
on every push to main and every pull request. The full corpus and the seeded faults are run
by hand.

## Reproducing

```text
PYTHON=pypy3 scripts/fetch_6502python.sh       # 6502-python at its pin into external/, with a venv
external/6502-python/.venv/bin/python external/6502-python/scripts/fetch_test_vectors.py
external/6502-python/.venv/bin/python external/6502-python/scripts/fetch_dormann_tests.py   # decimal needs cc65's ca65
scripts/rung1.sh
scripts/rung2.sh
scripts/rung3.sh
scripts/rung4.sh
scripts/rung5.sh
scripts/seeded_faults.py --vectors external/6502-python/tests/6502_test_vectors \
    --dormann external/6502-python/tests/dormann
```
