<!-- SPDX-License-Identifier: MIT -->
# 6502-rust-fast

> **Lineage:** 6502-python → 6502-rust → **6502-rust-fast** → famicom-rust-turbo ·
> fixes start in 6502-python and flow down by merges ·
> [family charter](https://github.com/alewman/emulator-lineage/blob/main/docs/charter.md)

The MOS 6502 is the 8-bit processor of the Apple II and the Atari 2600 and, with its decimal
mode disconnected, of the NES. This repository is the speed fork of
[6502-rust](https://github.com/alewman/6502-rust), the family's Rust 6502: the same code with
two small changes that make it faster, and a check that those changes alter nothing a host
can see. It keeps 6502-rust's crate name and whole public API, so a program switches to it
with one line in `Cargo.toml`.

**Choose this repository** only if the 6502 core is a measurable part of your program's time
on a small processor; it was made for an NES emulator on the New Nintendo 3DS. Otherwise use
6502-rust, which behaves identically and is the simpler thing to depend on. To learn the
chip, read [6502-python](https://github.com/alewman/6502-python).

## What works, and what does not

**Works.** Everything 6502-rust does, identically: all 256 NMOS opcodes, decimal mode, reset,
IRQ and NMI timing, every bus cycle, the NES's RP2A03, and saved states that load in either
crate. The speed gain is modest and depends on where it runs. On its own benchmark it is 1.13
to 1.21 times as fast as 6502-rust, on each of three code layouts.

**Not here.** A gain everywhere: inside the NES emulator it was built for
(famicom-rust-turbo), a desktop x86 processor shows no measurable change, and the New 3DS
runs about 1% faster (six runs of six), because the CPU core is a small share of that
emulator's time. Three other optimisations were tried, measured and removed
([docs/not-kept.md](docs/not-kept.md)). The crate is version 0.1.0 and not on crates.io.

**Not known.** Like 6502-rust, this adds no evidence about the real chip; it is checked
against 6502-rust and 6502-python only. Whether a one-level dispatch would pay on the 3DS
itself is an untested guess (not-kept.md).

## A short example

```toml
[dependencies]
sixfiveohtwo = { package = "sixfiveohtwo-fast", git = "https://github.com/alewman/6502-rust-fast" }
```

```rust
use sixfiveohtwo::{Bus, Frame, Mos6502};

struct Ram(Vec<u8>);
impl Bus for Ram {
    fn read(&mut self, address: u16, _: &mut Frame) -> u8 {
        self.0[address as usize]
    }
    fn write(&mut self, address: u16, value: u8, _: &mut Frame) {
        self.0[address as usize] = value;
    }
}

fn main() {
    let mut ram = Ram(vec![0; 0x10000]);
    ram.0[0x0200..0x0203].copy_from_slice(&[0xA9, 0x2A, 0xE8]); // LDA #$2A; INX
    let mut cpu = Mos6502::new(ram);
    cpu.pc = 0x0200;
    assert_eq!(cpu.step(), 2); // one instruction; returns the cycles it took
    assert_eq!(cpu.step(), 2);
    assert_eq!((cpu.a, cpu.x), (0x2A, 1));
}
```

The source is the same as for 6502-rust; only the `Cargo.toml` line differs. (The package is
`sixfiveohtwo-fast` and the library inside it is still `sixfiveohtwo`.) Rust 1.85 or newer.

## How it is tested, and what each test proves

A speed fork has two things to prove: that it behaves exactly as its parent, and that it is
faster where that matters.

| Check | What runs | Passing shows |
| --- | --- | --- |
| Side by side with 6502-rust (`tools/reflock`) | both crates in one process: Dormann's test programs, 2,000 random programs and an NES-shaped loop, with random interrupts, stretched reads, resets and state swaps | 2,108 of 2,108 cases identical over 270 million steps and 946 million bus accesses: same accesses, same cycles, same state after every step |
| 6502-rust's own rungs 1 to 5, run on this code | the test programs and the corpus 6502-rust passes, alone and side by side with 6502-python | the same counts as 6502-rust: 2,560,000 of 2,560,000 corpus cases a set, 4 of 4 and 11 of 11 side-by-side scenarios |
| `cargo test`, with nothing fetched | 1,000 cases of every opcode on both parts and rung 4's scenarios, against digests of 6502-python's answers, and 6502-python's interrupt-polling, interrupt and DMA-stall tests (57 tests in all) | this fork still gives the reference's answers; of 100 random one-place faults it noticed 90 |
| Seeded faults | 20 one-line faults put into the code one at a time | 20 of 20 caught, 0 missed: the checks can fail |
| Speed, three code layouts (`scripts/ab.sh`) | each side built three ways, timed in alternation | a change is kept only if it wins on every layout; a single build can win by luck of where the linker puts code |
| Speed on the target | the NES emulator on a New 3DS, with and without this fork | about 1% (0.5% to 1.6%), measured on the device |

The identity checks were last run in full on 2026-12-31, the timings on 2026-11-28; `src/` has
changed since the timings by `halted_address` (timed on 2026-12-29: no overall change), by one
test at an interrupt boundary (`skipped_poll`, 2026-12-30: level on two layouts, 9% slower on
one, on a busy machine), in comments and in the
formatting of the benchmark.
[docs/status.md](docs/status.md) has every command, count and timing table;
[docs/fast.md](docs/fast.md) describes the two changes and the side-by-side cases.

```console
cargo test --release         # every opcode and rung 4 by digest, rung 5: seconds, needs nothing else
scripts/ladder.sh            # the whole gate; 7 minutes with JOBS=3 on a busy machine
scripts/seeded_faults.py     # every fault through every check
scripts/ab.sh 1a7e134        # the benchmark against 6502-rust, three layouts
```

The gate needs a 6502-python checkout with its test files fetched; `docs/fast.md` says
where it looks.

## Where it sits in the family

This is one of a family of emulators that keeps three versions of each part. The Python one
is the specification, where hardware behaviour is defined and corrected; the Rust one
transcribes it line by line and must match it on every bus cycle; the fast one (this) may
optimise freely but must not change a cycle, and must show a speed gain on every code layout
it is measured on. A wrong behaviour found here is reported to 6502-python, fixed there, and
arrives here by merging 6502-rust. This fork was made from 6502-rust `1a7e134`.
[famicom-rust-turbo](https://github.com/alewman/famicom-rust-turbo), the family's NES
emulator for weak devices, depends on it at a fixed revision.

## More to read

- [docs/fast.md](docs/fast.md): the changes, the naming, the side-by-side cases, the fixtures.
- [docs/status.md](docs/status.md): the gate's counts, the timing tables, the 3DS runs.
- [docs/not-kept.md](docs/not-kept.md): what was tried and removed, with numbers.
- [docs/provenance.md](docs/provenance.md): where everything came from.
- [docs/handoff-brief.md](docs/handoff-brief.md): 6502-rust's original brief (history).

## Licence and credits

MIT; see [LICENSE](LICENSE). Nothing from outside is committed here: the corpus and the test
programs are read from a 6502-python checkout.

The behaviour is 6502-python's, by way of 6502-rust, and so are its sources: MOS's manuals,
groepaz's *No More Secrets*, the NESdev wiki and the Breaks wiki. The checks are Klaus
Dormann's functional test and Bruce Clark's decimal test in amb5l's ca65 port (GPL-3.0: run
as programs, never copied or redistributed) and Thomas Harte's SingleStepTests 65x02 (MIT).
No emulator's source code informed the core; [docs/provenance.md](docs/provenance.md) has the
record.
