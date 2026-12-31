<!-- SPDX-License-Identifier: MIT -->
# The fork: what changed and how it is checked

This text was the README's "Using it", "What changed, and what it measures" and "The gate"
sections until 2026-12-22. The counts and timings are in [status.md](status.md).

## What stays the same

Every bus access happens in the same order, on the same cycle, with the same values. The
frame each bus callback sees is the same, interrupts are taken at the same boundaries, and
`CpuState` is the same at every boundary, so save states can be exchanged either way. The
gate (`scripts/ladder.sh`) checks all of it against 6502-rust, and through 6502-rust's own
rungs against 6502-python. That is fidelity to the two parents, not evidence about the chip.
`halted_address` (6502-python `a55e10f`) is carried here as in 6502-rust:
`Frame::halted_address` holds the corrected address of a page-crossing indexed read while that
read is made; `tests/halted_address.rs` is the reference's test over the 244 non-JAM opcodes.

Forked with 6502-rust's history at its main `1a7e134`, whose `src/` is the same as
`71747eb`'s, the revision famicom-rust and famicom-rust-fast pin.

## Using it

Cargo refuses a package name that starts with a digit, so the package is `sixfiveohtwo-fast`.
That follows the family's `<upstream package>-fast` (z80-rust-fast, m68000-rust-fast), and
6502-rust's package is `sixfiveohtwo`. The library keeps the crate name `sixfiveohtwo` and
6502-rust's whole public API, unchanged: `Bus`, `Frame` and its public fields and methods,
`Part`, `Mos6502` (`new`, `rp2a03`, `step`, the register fields, `ane_constant`,
`lxa_constant`, `capture_state`, `restore_state`, `halted`), `CpuState`, `PollFields`,
`OPCODES`, `trace`. A host switches with one line in its `Cargo.toml`, in place of its
`sixfiveohtwo = { git = ".../6502-rust", ... }`:

```toml
sixfiveohtwo = { package = "sixfiveohtwo-fast", git = "https://github.com/alewman/6502-rust-fast", rev = "..." }
```

No source changes are needed (`use sixfiveohtwo::{Bus, Frame, Mos6502}` as before). This was
first checked by building famicom-rust-turbo `7796952` with a path form of that line, in a
scratch clone; famicom-rust-turbo has pinned this fork by git revision since 2026-11-28.

## What changed

Two changes to 6502-rust's code, both attributes, neither of them to behaviour:

1. `#[inline]` on alu's `add` and `subtract` and the four shifts. They are not generic, so a
   host crate's monomorphised core called them out of line (turbo has no LTO).
2. `#[cold]` and `#[inline(never)]` on the three rare sequences (reset, a JAM's idle cycle,
   interrupt entry). Inlined into `step()`, they made every boundary save their registers.
   `step()` in turbo's bench shrank from 916 to 315 bytes.

(1 and 2 are the whole behaviour-relevant diff to `src/`.) Tried and removed, with numbers: a
one-level 256-arm dispatch, `branch()` inlined, and `boundary_interrupt` inlined
([not-kept.md](not-kept.md)).

What it pays: on the New 3DS, turbo `5b29353` runs about 1% faster with it (six of six runs,
Super Tilt Bro, SMB and SMB3, one thread and threaded; measured on the device, on a second
machine that has the 3DS toolchain); on x86 the change is within noise. The core is a small
share of turbo's CPU thread on both.

## The gate

```text
scripts/ladder.sh            # 7 minutes with JOBS=3 on a busy machine (the default is JOBS=4)
scripts/ladder.sh --faults   # the same, then the seeded faults
scripts/seeded_faults.py     # every fault through every check
scripts/ab.sh 1a7e134        # the core bench against 6502-rust, three layouts
```

`ladder.sh` runs, in order, and stops at the first step that fails:

- The reference must be a clean 6502-python at the pin.
- `cargo fmt --check` and clippy `-D warnings`, on the rustup stable toolchain.
- `cargo test`: every opcode and rung 4's scenarios against digests of 6502-python's answers
  (`tests/digests.rs`, with nothing fetched), rung 5, `tests/halted_address.rs`, the
  reference's interrupt-polling, interrupt and DMA-stall tests (`tests/interrupt_polling.rs`,
  `tests/interrupts.rs`, `tests/dma_stall.rs`), the doc test.
- `scripts/test_scripts.py` and `scripts/test_gate.py`: the rung scripts, the ladder and the
  fault runner refuse empty input, crashed or killed programs and an earlier run's output.
- `make_digests.py --check`: the digests are what the reference gives.
- Rung 1: Dormann in lockstep with 6502-python.
- Rung 2: SingleStepTests 65x02 on both parts, all 2,560,000 cases each.
- Rung 3: Dormann natively.
- Rung 4: the interrupt, DMA and JAM scenarios in lockstep with 6502-python.
- Rung 5: the frame carrying a toy part.
- `tools/reflock`: both crates in one process, stepped side by side; all 2,108 cases.

`SKIP_PYTHON=1` leaves out the pin, the digests' check and rungs 1 and 4, and the last line then
says that they were NOT RUN.

`seeded_faults.py` runs the unchanged source first, then a changed comment; both must pass every
check, or nothing is concluded. Only a check that ran to its end and said no, or a panic in the
core itself, has caught a fault. A time limit, a kill, missing input or a full disk is NOT JUDGED;
a fault that does not build or whose text is not there BREAKS. Either makes the exit non-zero.

`tools/reflock` compares every access (read or write, address, value) and the frame's public
fields as each callback sees them, since a host may read them (all but `halted_address` while
the reference pin `1a7e134` predates it; the unit test holds that field). After every step it
compares the cycles, `CpuState` and the frame. Its cases:

- Dormann's two programs to their traps, on both parts, plain and with RDY stalls and
  `dma_stalled`.
- 2,000 random 64 KB programs on either part. A seeded host raises and drops IRQ and NMI inside
  bus cycles (two changes in one cycle among them), stretches reads with `note_stall` (requests
  made in the halted cycles), requests and cancels resets, and round-trips the state. It also
  moves the state into a fresh CPU, each side loading the other side's captured state.
- 100 runs of the bench's NES-shaped frame loop under the same host.

The reference is 6502-rust `1a7e134` by git, pinned in `tools/reflock/Cargo.lock`.

Fixtures are read from outside the repository. `REFERENCE` is a 6502-python checkout with a
`.venv` (default `external/6502-python`, then `../6502-rust/external/6502-python`). `VECTORS`
and `DORMANN` default to that checkout's `tests/`, then `../6502-python/tests/`. Nothing
third-party is committed.

Continuous integration (`.github/workflows/ci.yml`, inherited from 6502-rust) runs the
format check, the lints, `cargo test`, the two script tests, the digests' check, and 6502-rust's
rungs 1, 3 and 4 with rung 2 on a sample. It does not run `tools/reflock`, the seeded faults or
the timings; those are run by hand with the commands above.
