<!-- SPDX-License-Identifier: MIT -->
# Provenance

This crate is a transcription of
[6502-python](https://github.com/alewman/6502-python) at `741419a` (named
`828b619` since that repository's history rewrite of 2026-11-21, the same
tree), with `halted_address` from `a55e10f` and a restored state's
`skipped_poll` from `8f97d97` (pin `5d594c2`; MIT, same author), so its core inherits that repository's verdicts
(6502-python `docs/provenance.md`, audit wave 1, 2026-11-13: every part
**clean**, no GPL or LGPL code and no emulator source behind the core).
This file covers only what this repository adds.

| Part | From | Licence | Verdict |
| --- | --- | --- | --- |
| `src/*.rs` (core, frame, trace) | 6502-python, module by module, with its hardware comments | MIT (same family) | clean (inherited) |
| `src/bin/sst.rs`, `src/bin/dormann.rs`, `src/bin/trace.rs` | own runners for the reference's oracles | MIT | clean |
| `conformance/scenarios/*.json`, `scripts/make_scenarios.py` | hand-assembled programs written here | MIT | clean |
| `scripts/*.py`, `scripts/*.sh` (lockstep, seeded faults, rungs, fetch) | own work; run 6502-python's own reader and fetchers | MIT | clean |
| `tests/digests.rs`, `tests/digests.txt`, `scripts/make_digests.py` | own work; the digests are computed from 6502-python's answers to seeded cases | MIT | clean |
| `tests/frame_part.rs` (a toy part on the frame) | own work | MIT | clean |
| `tests/halted_address.rs` | 6502-python's `tests/test_halted_address.py`, ported | MIT (same family) | clean |
| `tests/interrupt_polling.rs`, `tests/interrupts.rs`, `tests/dma_stall.rs` | 6502-python's `tests/test_interrupt_polling.py` (22 tests), `tests/test_interrupts.py` (13) and `tests/test_dma_stall.py` (5), ported; one Python test has no Rust counterpart (the file says why) and one Rust assertion is hand-made from docs/cpu-state.md | MIT (same family) | clean |

Fixtures: SingleStepTests 65x02 (MIT) and Klaus Dormann's / Bruce Clark's
tests (GPL-3.0, run as programs) are fetched by the reference's scripts into
the gitignored `external/`; nothing third-party is committed, in the tree or
in history (two commits when audited, `76767e4` and `71747eb`; the names of
every file added since were checked on 2026-12-22, and none is third-party).

Counts: 6 clean, 0 cite, 0 rewrite, 0 unclear. SPDX headers
(`SPDX-License-Identifier: MIT`) on every source, script, workflow and Markdown
file since 2026-11-29 (charter rule 2).

`provenance_check.py` was not run: there is no permissive emulator source
behind this crate to compare against.
