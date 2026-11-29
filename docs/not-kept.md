<!-- SPDX-License-Identifier: MIT -->
# Tried and not kept

Each was measured with `scripts/ab.sh` (the core bench, alternating best of 10, CPU 12, on the
default, nf5 and nf6 layouts) and, where it could matter to the customer, inside
famicom-rust-turbo (Super Tilt Bro, `famicom-bench`, alternating best of 8, three layouts). The
machine is shared (load 6 to 10). Two builds of identical source, differing only in their
checkout's path, already differ by up to 4% on the core bench (functional x0.959, 2026-11-28),
so only results that hold on every layout count.

- **One-level dispatch** (`src/execute.rs`, generated from `OPCODES` by `scripts/gen_execute.py`:
  one 256-arm match whose arms make the mode's cycles and then the handler's, in place of the
  table, the mode's match and the handler's match). Kept in `eb21ce1`, removed in `6014994`.
  - Core bench against the fork point: overall x1.114 / x1.176 / x1.128 (functional x1.125 to
    x1.236, decimal x1.196 to x1.271, nes x1.003 to x1.034).
  - On top of the cold sequences (`47e2a79`) the table dispatch was slower on the RAM-bus
    workloads (functional x0.819 to x0.830, decimal x0.787 to x0.800) but not on the NES-shaped
    one (nes x1.030, x0.975, x1.036: no consistent sign).
  - In famicom-rust-turbo, one-level against table (both with the cold sequences): x1.001,
    x1.000, x0.998 one thread; with the PPU worker against the fork point, x0.995 / x0.999 /
    x1.001 against the table's x0.998 / x1.005 / x1.000. Nothing either way.
  - Cost: the core's code in turbo's `famicom-bench` grew from 9,431 to 17,230 bytes (17,344
    with the cold sequences, against 9,800 for the table form), which the New 3DS's 16 KiB L1
    instruction cache is the wrong place to spend.
  - Not kept: it pays only on a host whose bus costs nothing, and the customer's bus does not.
    HYPOTHESIS, untested: on the ARM11 (no prediction of indirect jumps) the saved jump is worth
    about 8 cycles an instruction, roughly 0.4% of the 3DS CPU thread at 0.8x real time; the
    7.5 KB it adds may cost more in I-cache misses. Only a device run would settle it.
- **`#[inline]` on `branch()`**: x0.999, x1.001, x1.000 overall. No change; LLVM's choice stands.
- **`#[inline]` on `Frame::boundary_interrupt`** (called from `step()` whenever a request or a
  remembered poll is pending): nes x0.983, x0.909, x0.999. Slower. Not kept.

Not tried, and why: `#[inline]` on the request methods a host calls (`request_maskable_interrupt`
and the rest). famicom-rust-turbo's board calls them only when a line changes, not every cycle.
