# Status and build record

What was measured, with the command, the count, the commit and the date. All runs were on
2026-11-28, on the Linux machine (i9-13900K, shared, load 6 to 10), rustc 1.93.1, PyPy
7.3.20. Speed was timed on P-core CPU 12 (and CPUs 10 and 12 for turbo's PPU worker).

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
turbo on x86. The New 3DS, the target that matters, has not been measured.

Single thread, A at the default layout: 1,372 frames/s here. The desktop profile (turbo's
`famicom-profile`, 6,000 frames) puts the core's own time (`step`, `execute`, the dispatch, the
bus wrapper) at about 6 to 8% self. Even a core twice as fast would be at this bench's noise
floor.

## The New 3DS target (armv6k-nintendo-3ds)

- **Not built here.** This machine has no 3DS toolchain: no devkitARM, no `rust-src` for
  `-Zbuild-std` (the rustup nightly is 1.78 with x86_64 std only), and no 32-bit ARM target
  installed (stable has aarch64 and wasm32 only). A build needs the gaming PC's setup, as
  famicom-3ds is built now.
- **By inspection** (`src/` except `trace.rs`, which is tooling turbo does not call): no `u64`
  or `i64`, no division or remainder, no floats, no atomics. Cycles are `u32`. ADC and SBC use
  `u32` and `i32` adds. The decimal paths use compares and adds.
- **Dispatch stays table-driven and compact.** The core's code in turbo's x86 `famicom-bench`
  is 9,800 bytes, against 9,431 at 6502-rust. The one-level dispatch, which would have been
  17,344, was removed (docs/not-kept.md).
- **Untested on the device.** Whether the cold sequences and the inlined helpers pay on the
  ARM11 is a HYPOTHESIS. They cut instructions on every boundary (fewer register saves in
  `step()`, no call for ADC/SBC/shifts), which an in-order core should feel more than the
  desktop does. A famicom-3ds run with the one-line switch would settle it.
