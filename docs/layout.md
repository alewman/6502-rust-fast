<!-- SPDX-License-Identifier: MIT -->
# Layout

How the Rust source follows the Python reference. This text was the README's "Layout"
section until 2026-12-22.

Each `src/*.rs` file is the transcription of one `sixfiveohtwo/*.py` module of 6502-python,
with the same handler names, the same 256-entry dispatch table (generated from the
reference's) and the hardware comments carried over: `frame` (`CPUFrame`), `core`, `alu`,
`control`, `loads`, `shifts`, `undocumented`, `dispatch`, `cpu`, `state`, `trace`. Where
Rust forced a difference, the module header says so; the one that matters is the bus (a
callback cannot reach the CPU while the CPU is calling it, so the bus gets `&mut Frame`).

## The bus and the frame

Every cycle is one bus call, dummy reads and read-modify-write dummy writes included, in the
chip's order. Each call also gets the CPU's `Frame`, so a device can raise or drop IRQ and
NMI during the cycle it happens in, say that RDY is stretching a read (`note_stall`), or set
`dma_stalled` (SHA, SHX, SHY and TAS drop their AND after a stretched cycle N).

## The 65xx-family base

`frame::Frame` and the `frame::Part` trait are the reference's `CPUFrame`: the interrupt
requests, the poll (sampled at the end of an instruction's second-to-last cycle; CLI, SEI
and PLP change I after it; BRK, interrupt entries and reset do not poll) and `step()`'s
skeleton. A core for another part (a 65C816, as `65816-python` builds on the Python frame)
implements `Part`'s four hooks and inherits none of the NMOS handlers; `tests/frame_part.rs`
does exactly that with a toy part.

## Not transcribed

The reference's debugger, command console and disassembler (Python-side tooling). A trace
written here carries each instruction's address and bytes, and the reference's reader
disassembles them.
