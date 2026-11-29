// SPDX-License-Identifier: MIT
//! The core's benchmark: three workloads on a plain RAM bus, so the time is
//! the core's own, with a checksum of what they computed (cycles, registers,
//! memory) so a faster build that computes something else is refused by
//! `scripts/ab.py`.
//!
//!     bench [--repeat N] [WORKLOAD ...]
//!
//! - `functional`: Klaus Dormann's functional test on `Mos6502`, to its
//!   success trap (30,646,177 instructions); `DORMANN` names the folder that
//!   holds `bin_files/6502_functional_test.bin` (default: the sibling
//!   6502-python checkout's `tests/dormann`).
//! - `decimal`: the decimal test, on `Mos6502`, to its trap.
//! - `nes`: an RP2A03 shaped like an NES game's frame loop (`NES_PROGRAM`
//!   below): an NMI every 29,781 cycles, an IRQ every 7,457 cycles
//!   acknowledged by a write, and a two-cycle RDY stall on every 97th read
//!   (`note_stall`), so the poll, interrupt entries and the stall hooks are
//!   on the path; 40,000,000 cycles.
//!
//! The time is this thread's time on a CPU (`/proc/thread-self/schedstat`),
//! not the wall clock, as famicom-bench measures it.

use sixfiveohtwo::{Bus, Frame, Mos6502};

fn cpu_ns() -> u64 {
    match std::fs::read_to_string("/proc/thread-self/schedstat") {
        Ok(text) => text.split_whitespace().next().unwrap().parse().unwrap(),
        Err(_) => {
            // Not Linux: the wall clock.
            use std::time::{SystemTime, UNIX_EPOCH};
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos() as u64
        }
    }
}

struct Ram(Box<[u8; 0x10000]>);

impl Bus for Ram {
    #[inline]
    fn read(&mut self, address: u16, _: &mut Frame) -> u8 {
        self.0[address as usize]
    }
    #[inline]
    fn write(&mut self, address: u16, value: u8, _: &mut Frame) {
        self.0[address as usize] = value;
    }
}

fn ram(image: &[u8]) -> Ram {
    let mut memory = Box::new([0u8; 0x10000]);
    memory[..image.len()].copy_from_slice(image);
    Ram(memory)
}

/// FNV-1a over a byte slice, folded into `hash`.
fn fold(mut hash: u32, bytes: &[u8]) -> u32 {
    for &b in bytes {
        hash = (hash ^ b as u32).wrapping_mul(0x0100_0193);
    }
    hash
}

fn state_hash<T: Bus>(cpu: &Mos6502<T>, memory: &[u8], cycles: u64) -> u32 {
    let s = cpu.capture_state();
    let mut h = fold(0x811C_9DC5, &cycles.to_le_bytes());
    h = fold(h, &[s.a, s.x, s.y, s.s, s.p, (s.pc >> 8) as u8, s.pc as u8]);
    fold(h, memory)
}

/// Run to a `JMP *` trap; return (instructions, cycles, check).
fn dormann(image: &[u8]) -> (u64, u64, u32) {
    let mut cpu = Mos6502::new(ram(image));
    cpu.pc = 0x0400;
    let (mut steps, mut cycles) = (0u64, 0u64);
    let mut previous = 0xFFFF_FFFFu32;
    loop {
        let pc = cpu.pc;
        if pc as u32 == previous {
            break;
        }
        previous = pc as u32;
        cycles += cpu.step() as u64;
        steps += 1;
    }
    let check = state_hash(&cpu, &cpu.bus.0[..], cycles);
    (steps, cycles, check)
}

#[path = "../../bench/nes_program.rs"]
mod nes_program;
use nes_program::{NES_IRQ, NES_NMI, NES_PROGRAM, NES_SUB};

struct NesBus {
    memory: Box<[u8; 0x10000]>,
    cycle: u64,
    next_nmi: u64,
    next_irq: u64,
    reads: u32,
}

impl Bus for NesBus {
    #[inline]
    fn read(&mut self, address: u16, frame: &mut Frame) -> u8 {
        self.tick(frame);
        self.reads = self.reads.wrapping_add(1);
        if self.reads % 97 == 0 {
            // A two-cycle stall, as a DMC fetch makes.
            frame.note_stall();
            self.tick(frame);
            frame.note_stall();
            self.tick(frame);
            frame.note_stall();
            frame.dma_stalled = true;
        } else {
            frame.dma_stalled = false;
        }
        self.memory[address as usize]
    }
    #[inline]
    fn write(&mut self, address: u16, value: u8, frame: &mut Frame) {
        self.tick(frame);
        if address == 0x4017 {
            frame.clear_maskable_interrupt();
        }
        self.memory[address as usize] = value;
    }
}

impl NesBus {
    #[inline]
    fn tick(&mut self, frame: &mut Frame) {
        self.cycle += 1;
        if self.cycle >= self.next_nmi {
            self.next_nmi += 29_781;
            frame.request_non_maskable_interrupt();
        }
        if self.cycle >= self.next_irq {
            self.next_irq += 7_457;
            frame.request_maskable_interrupt();
        }
    }
}

fn nes() -> (u64, u64, u32) {
    let mut memory = Box::new([0u8; 0x10000]);
    memory[0x8000..0x8000 + NES_PROGRAM.len()].copy_from_slice(NES_PROGRAM);
    memory[0x8040..0x8040 + NES_SUB.len()].copy_from_slice(NES_SUB);
    memory[0x8080..0x8080 + NES_NMI.len()].copy_from_slice(NES_NMI);
    memory[0x80C0..0x80C0 + NES_IRQ.len()].copy_from_slice(NES_IRQ);
    for (i, b) in memory[0x0300..0x0500].iter_mut().enumerate() {
        *b = (i as u8).wrapping_mul(37).wrapping_add(11);
    }
    memory[0x20] = 0x00;
    memory[0x21] = 0x04;
    memory[0xFFFA..].copy_from_slice(&[0x80, 0x80, 0x00, 0x80, 0xC0, 0x80]);
    let bus = NesBus {
        memory,
        cycle: 0,
        next_nmi: 29_781,
        next_irq: 7_457,
        reads: 0,
    };
    let mut cpu = Mos6502::rp2a03(bus);
    cpu.frame.request_reset();
    let (mut steps, mut cycles) = (0u64, 0u64);
    while cycles < 40_000_000 {
        cycles += cpu.step() as u64;
        steps += 1;
    }
    let mut check = state_hash(&cpu, &cpu.bus.memory[..], cycles);
    check = fold(check, &cpu.bus.cycle.to_le_bytes());
    (steps, cycles, check)
}

fn main() {
    let mut repeat = 1u32;
    let mut workloads = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--repeat" => repeat = args.next().expect("--repeat N").parse().expect("a number"),
            _ => workloads.push(arg),
        }
    }
    if workloads.is_empty() {
        workloads = vec!["functional".into(), "decimal".into(), "nes".into()];
    }
    let dormann_dir = std::env::var("DORMANN").unwrap_or_else(|_| {
        format!(
            "{}/../6502-python/tests/dormann",
            env!("CARGO_MANIFEST_DIR")
        )
    });
    let mut total_ns = 0u64;
    let mut total_check = 0x811C_9DC5u32;
    for name in &workloads {
        let image = match name.as_str() {
            "functional" => Some(
                std::fs::read(format!("{dormann_dir}/bin_files/6502_functional_test.bin"))
                    .expect("the functional test"),
            ),
            "decimal" => Some(
                std::fs::read(format!("{dormann_dir}/6502_decimal_test.bin"))
                    .expect("the decimal test"),
            ),
            "nes" => None,
            other => panic!("unknown workload {other}"),
        };
        let mut best = u64::MAX;
        let mut result = (0, 0, 0);
        for _ in 0..repeat {
            let start = cpu_ns();
            result = match &image {
                Some(image) => dormann(image),
                None => nes(),
            };
            best = best.min(cpu_ns() - start);
        }
        let (steps, cycles, check) = result;
        total_ns += best;
        total_check = fold(total_check, &check.to_le_bytes());
        println!(
            "{name}: {steps} instructions, {cycles} cycles, {:.4} s, {:.1} M cycles/s, check {check:08X}",
            best as f64 / 1e9,
            cycles as f64 / (best as f64 / 1e3)
        );
    }
    println!(
        "total {:.4} s, check {total_check:08X}",
        total_ns as f64 / 1e9
    );
}
