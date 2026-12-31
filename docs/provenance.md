<!-- SPDX-License-Identifier: MIT -->
# Provenance

This crate is a fork of [6502-rust](https://github.com/alewman/6502-rust) at main `1a7e134`
(MIT, same author), with its history. 6502-rust is a transcription of 6502-python `741419a`
(828b619 after its history rewrite, the same tree), with `halted_address` from `a55e10f`
and a restored state's `skipped_poll` from `8f97d97` (pin `5d594c2`). Its `docs/provenance.md` (audit wave 1)
gives every part a verdict of **clean**: no GPL or LGPL code, and no emulator source behind the
core. Those verdicts carry over. This file covers what the fork adds or changes.

| Part | From | Licence | Verdict |
| --- | --- | --- | --- |
| `src/*.rs` (inherited) | 6502-rust `1a7e134`. Changes here: `#[inline]` on alu's add and subtract and the four shifts; `#[cold]` and `#[inline(never)]` on the three rare sequences in `cpu.rs` | MIT (same family) | clean (inherited) |
| `src/bin/bench.rs`, `bench/nes_program.rs` | own work. The NES-shaped program is hand-assembled here | MIT | clean |
| `tools/reflock` (the lockstep against 6502-rust) | own work; links 6502-rust `1a7e134` by git | MIT | clean |
| `scripts/ladder.sh`, `ab.sh`, `ab.py`, `seeded_faults.py`, `test_gate.py` | own work, in the shape of famicom-rust-fast's and m68000-rust-fast's (same family). The fault list carries 6502-rust's faults, and since 2026-12-30 the ladder and the fault runner carry its rules | MIT | clean |
| `scripts/rung*.sh`, `lockstep.py`, `test_scripts.py`, `make_scenarios.py`, `reference_trace.py`, `compare_traces.py`, `fetch_6502python.sh`, `conformance/` | 6502-rust, unchanged | MIT | clean (inherited) |
| `tests/digests.rs`, `tests/digests.txt`, `scripts/make_digests.py` | 6502-rust, unchanged (`JOBS` in `make_digests.py` began here and is 6502-rust's too since 2026-12-30); the digests are computed from 6502-python's answers to seeded cases | MIT | clean (inherited) |
| `tests/halted_address.rs`, `src/frame.rs`'s `halted_address`, `src/core.rs`'s `indexed` | 6502-python's `tests/test_halted_address.py` and `a55e10f`, ported (the same carry as 6502-rust's) | MIT (same family) | clean |
| `tests/interrupt_polling.rs`, `tests/interrupts.rs`, `tests/dma_stall.rs`, the three faults of 2026-12-31 | 6502-python's `tests/test_interrupt_polling.py` (22 tests), `tests/test_interrupts.py` (13) and `tests/test_dma_stall.py` (5), ported by 6502-rust `e70e648` (one Python test has no Rust counterpart and one Rust assertion is hand-made; the files say why) | MIT (same family) | clean |

The fixtures are the ones 6502-rust uses. SingleStepTests 65x02 is MIT; Klaus Dormann's and
Bruce Clark's tests are GPL-3.0 and are only run as programs. They are read from outside the
repository (a 6502-python checkout's `tests/`), and nothing third-party is committed.

No emulator source was open while this fork was written. Only the family's own repositories
were read: 6502-rust, famicom-rust-turbo's board and bench, and the -fast forks' scripts.

SPDX headers (`SPDX-License-Identifier: MIT`) are on every source, script, workflow and
Markdown file: 6502-rust's since its c1d07d6 (merged here), the fork's own since it began.

## Author respect

Nothing here comes through a set-aside lineage. 6502-rust's sources are its reference's: MOS's
manuals, groepaz's NMS, the NESdev wiki and SingleStepTests. None of them is furrtek's or in his
lineage.

## Owed

Nothing. The SPDX headers on the inherited files (`src/*.rs`, `tests/`, the inherited
scripts) were owed when this file was written; the header pass was made upstream (6502-rust
`c1d07d6`) and arrived here by merge (`1becac5`), so that the two trees' texts do not drift
apart. Files new in this fork have carried the header from the start.
