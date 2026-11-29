<!-- SPDX-License-Identifier: MIT -->
# 6502-rust-fast

> **Lineage:** 6502-python → 6502-rust → **6502-rust-fast** → famicom-rust-turbo (candidate) ·
> fixes start in 6502-python and flow down by merges ·
> [family charter](https://github.com/alewman/emulator-lineage/blob/main/docs/charter.md)

The fast tier of [6502-rust](https://github.com/alewman/6502-rust), the family's NMOS 6502 and
RP2A03 core. Every bus access happens in the same order, on the same cycle, with the same
values. The frame each bus callback sees is the same, interrupts are taken at the same
boundaries, and `CpuState` is the same at every boundary, so save states can be exchanged
either way. The gate (`scripts/ladder.sh`) checks all of it against 6502-rust, and through
6502-rust's own rungs against 6502-python. It is built for famicom-rust-turbo on the New 3DS,
where the CPU thread is what limits speed.

Remote: github.com/alewman/6502-rust-fast (private; CI disabled there to save private minutes, the ladder is the gate). Forked with 6502-rust's history at its main `1a7e134`, whose `src/` is
the same as `71747eb`'s, the revision famicom-rust, -fast and -turbo pin.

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
sixfiveohtwo = { package = "sixfiveohtwo-fast", path = "../6502-rust-fast" }
```

No source changes are needed (`use sixfiveohtwo::{Bus, Frame, Mos6502}` as before). This was
checked by building famicom-rust-turbo `7796952` with that line, in a scratch clone. With a
remote, the line would be `{ package = "sixfiveohtwo-fast", git = "...", rev = "..." }`.

## What changed, and what it measures

Two changes to 6502-rust's code, both attributes, neither of them to behaviour:

1. `#[inline]` on alu's `add` and `subtract` and the four shifts. They are not generic, so a
   host crate's monomorphised core called them out of line (turbo has no LTO).
2. `#[cold]` and `#[inline(never)]` on the three rare sequences (reset, a JAM's idle cycle,
   interrupt entry). Inlined into `step()`, they made every boundary save their registers.
   `step()` in turbo's bench shrank from 916 to 315 bytes.

(1 and 2 are the whole diff to `src/`.) Tried and removed, with numbers: a one-level 256-arm
dispatch, `branch()` inlined, and `boundary_interrupt` inlined
([docs/not-kept.md](docs/not-kept.md)).

What it pays: on the New 3DS, turbo `5b29353` runs about 1% faster with it (six of six runs,
Super Tilt Bro, SMB and SMB3, one thread and threaded; measured on the device by the gaming PC);
on x86 the change is within noise. The core is a small share of turbo's CPU thread on both.
The measurements, the gate's counts and the 3DS runs are in [docs/status.md](docs/status.md).

## The gate

```text
scripts/ladder.sh            # JOBS=6; about 50 s
scripts/seeded_faults.py     # every fault through every check
scripts/ab.sh 1a7e134        # the core bench against 6502-rust, three layouts
```

`ladder.sh` runs, in order:

- `cargo test`: rung 5, the frame carrying a toy part.
- Rung 2: SingleStepTests 65x02 on both parts.
- Rung 3: Dormann natively.
- Rungs 1 and 4: Dormann and the interrupt, DMA and JAM scenarios in lockstep with 6502-python.
- `tools/reflock`: both crates in one process, stepped side by side.

`tools/reflock` compares every access (read or write, address, value) and the frame's public
fields as each callback sees them, since a host may read them. After every step it compares the
cycles, `CpuState` and the frame. Its cases:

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

## Licence

MIT (`LICENSE`). Provenance: [docs/provenance.md](docs/provenance.md).
`docs/handoff-brief.md` is 6502-rust's brief, inherited.
