// SPDX-License-Identifier: MIT
//! Reset, IRQ, NMI and JAM: the boundaries SingleStepTests does not cover.
//! Ported from 6502-python's `tests/test_interrupts.py` (pin `5d594c2`).
//!
//! SingleStepTests runs one instruction from a register image, so the start
//! sequence, interrupt entry, the one-instruction delay after CLI, SEI and PLP,
//! and JAM's aftermath are checked here, bus cycle by cycle, against the
//! sources the core cites (PM section 9.2; HM p. A-11; NMS pp. 83, 47; NESdev).

use sixfiveohtwo::{Bus, Frame, Mos6502};

// Programs sit at $0200; the vectors point at $0300 (IRQ), $0400 (NMI), $0500 (reset).
const VECTORS: [u8; 6] = [0x00, 0x04, 0x00, 0x05, 0x00, 0x03]; // $FFFA NMI, $FFFC RESET, $FFFE IRQ/BRK
const NOP: u8 = 0xEA;
const CLI: u8 = 0x58;
const SEI: u8 = 0x78;
const PLP: u8 = 0x28;
const INX: u8 = 0xE8;
const BRK: u8 = 0x00;
const JAM: u8 = 0x02;
const FLAG_I: u8 = 0x04;

/// One bus access as the host logs it: ("r" | "w", address, value).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Access {
    Read(u16, u8),
    Write(u16, u8),
}

/// A 64 KiB RAM host that logs every bus access. `nmi_after_write_at` names an
/// address whose write raises the NMI line, as a device's write callback would.
struct Host {
    memory: Vec<u8>,
    accesses: Vec<Access>,
    nmi_after_write_at: Option<u16>,
}

impl Host {
    fn new(program: &[u8]) -> Self {
        let mut memory = vec![0u8; 0x10000];
        memory[0x0200..0x0200 + program.len()].copy_from_slice(program);
        Host {
            memory,
            accesses: Vec::new(),
            nmi_after_write_at: None,
        }
    }

    fn load(&mut self, address: u16, data: &[u8]) {
        let start = address as usize;
        self.memory[start..start + data.len()].copy_from_slice(data);
    }
}

impl Bus for Host {
    fn read(&mut self, address: u16, _frame: &mut Frame) -> u8 {
        let value = self.memory[address as usize];
        self.accesses.push(Access::Read(address, value));
        value
    }

    fn write(&mut self, address: u16, value: u8, frame: &mut Frame) {
        self.accesses.push(Access::Write(address, value));
        self.memory[address as usize] = value;
        if self.nmi_after_write_at == Some(address) {
            frame.request_non_maskable_interrupt();
        }
    }
}

/// A CPU on a Host: program at $0200, vectors loaded, I set (P = $24) as a new CPU.
fn host(program: &[u8]) -> Mos6502<Host> {
    let mut bus = Host::new(program);
    bus.load(0xFFFA, &VECTORS);
    let mut cpu = Mos6502::new(bus);
    cpu.pc = 0x0200;
    cpu
}

/// Step once with a fresh access log; every cycle is one bus access.
fn step(cpu: &mut Mos6502<Host>) -> u32 {
    cpu.bus.accesses.clear();
    let cycles = cpu.step();
    assert_eq!(
        cycles as usize,
        cpu.bus.accesses.len(),
        "every cycle is exactly one bus access"
    );
    cycles
}

#[test]
fn reset_is_seven_cycles_three_stack_reads_and_no_writes() {
    let mut cpu = host(&[]);
    cpu.s = 0x40;
    cpu.p = 0x20;
    cpu.frame.request_reset();
    assert_eq!(step(&mut cpu), 7);
    assert_eq!(
        cpu.bus.accesses,
        vec![
            Access::Read(0x0200, 0),
            Access::Read(0x0200, 0),
            Access::Read(0x0140, 0),
            Access::Read(0x013F, 0),
            Access::Read(0x013E, 0),
            Access::Read(0xFFFC, 0x00),
            Access::Read(0xFFFD, 0x05),
        ]
    );
    assert_eq!((cpu.pc, cpu.s, cpu.p), (0x0500, 0x3D, 0x20 | FLAG_I));
    assert!(!cpu.frame.reset_pending);
}

#[test]
fn irq_entry_pushes_pc_and_p_with_b_clear() {
    let mut cpu = host(&[NOP]);
    cpu.s = 0xFF;
    cpu.p = 0x20 | 0x01; // I clear, C set
    cpu.frame.request_maskable_interrupt();
    assert_eq!(step(&mut cpu), 7);
    assert_eq!(
        cpu.bus.accesses,
        vec![
            Access::Read(0x0200, NOP),
            Access::Read(0x0200, NOP),
            Access::Write(0x01FF, 0x02),
            Access::Write(0x01FE, 0x00),
            Access::Write(0x01FD, 0x21),
            Access::Read(0xFFFE, 0x00),
            Access::Read(0xFFFF, 0x03),
        ]
    );
    assert_eq!(cpu.pc, 0x0300);
    assert_ne!(cpu.p & FLAG_I, 0);
    assert!(
        cpu.frame.maskable_interrupt_pending(),
        "IRQ is a level: the device releases it, not the CPU"
    );
}

#[test]
fn masked_irq_waits_while_i_is_set() {
    let mut cpu = host(&[NOP]);
    cpu.p = 0x24;
    cpu.frame.request_maskable_interrupt();
    assert_eq!(step(&mut cpu), 2); // the NOP: I is set
    assert_eq!(cpu.pc, 0x0201);
}

#[test]
fn nmi_is_edge_latched_and_ignores_i() {
    let mut cpu = host(&[NOP]);
    cpu.s = 0xFF;
    cpu.p = 0x24;
    cpu.frame.request_non_maskable_interrupt();
    cpu.frame.request_non_maskable_interrupt(); // coalesces
    assert_eq!(step(&mut cpu), 7);
    assert_eq!(cpu.pc, 0x0400);
    assert!(!cpu.frame.non_maskable_interrupt_pending());
    cpu.bus.load(0x0400, &[NOP]);
    assert_eq!(step(&mut cpu), 2); // one edge, one NMI
}

#[test]
fn nmi_wins_over_irq_at_the_same_boundary() {
    let mut cpu = host(&[NOP]);
    cpu.p = 0x20;
    cpu.frame.request_maskable_interrupt();
    cpu.frame.request_non_maskable_interrupt();
    let _ = step(&mut cpu);
    assert_eq!(cpu.pc, 0x0400);
}

#[test]
fn cli_lets_one_more_instruction_run_before_a_waiting_irq() {
    let mut cpu = host(&[CLI, INX, INX]);
    cpu.p = 0x24;
    cpu.frame.request_maskable_interrupt();
    let _ = step(&mut cpu); // CLI: the poll saw I set
    assert_eq!(cpu.pc, 0x0201);
    let _ = step(&mut cpu); // INX runs before the IRQ is taken
    assert_eq!((cpu.pc, cpu.x), (0x0202, 1));
    assert_eq!(step(&mut cpu), 7);
    assert_eq!(cpu.pc, 0x0300);
}

#[test]
fn sei_still_takes_an_irq_polled_before_it() {
    let mut cpu = host(&[SEI, INX]);
    cpu.s = 0xFF;
    cpu.p = 0x20;
    let _ = step(&mut cpu); // SEI with no IRQ yet
    cpu.frame.request_maskable_interrupt();
    assert_eq!(step(&mut cpu), 7, "the poll after SEI saw I clear");
    assert_eq!(cpu.pc, 0x0300);
    assert_ne!(
        cpu.bus.memory[0x01FD] & FLAG_I,
        0,
        "the pushed P already has I set"
    );
}

#[test]
fn plp_clearing_i_delays_a_waiting_irq_by_one_instruction() {
    let mut cpu = host(&[PLP, INX]);
    cpu.s = 0xFE;
    cpu.bus.memory[0x01FF] = 0x20; // P with I clear
    cpu.p = 0x24;
    cpu.frame.request_maskable_interrupt();
    let _ = step(&mut cpu);
    assert_eq!(cpu.p, 0x20);
    let _ = step(&mut cpu);
    assert_eq!(cpu.x, 1);
    assert_eq!(step(&mut cpu), 7);
}

#[test]
fn rti_restoring_i_clear_takes_a_waiting_irq_at_once() {
    let mut cpu = host(&[0x40]); // RTI
    cpu.s = 0xFC;
    cpu.bus.load(0x01FD, &[0x20, 0x00, 0x06]); // P (I clear), return address $0600
    cpu.p = 0x24;
    cpu.frame.request_maskable_interrupt();
    let _ = step(&mut cpu);
    assert_eq!(cpu.pc, 0x0600);
    assert_eq!(step(&mut cpu), 7);
    assert_eq!(cpu.pc, 0x0300);
}

#[test]
fn nmi_during_brk_takes_the_nmi_vector_with_brks_frame() {
    let mut cpu = host(&[BRK, 0xFF]);
    cpu.s = 0xFF;
    cpu.p = 0x20;
    cpu.bus.nmi_after_write_at = Some(0x01FF); // the NMI edge arrives during BRK's first push
    assert_eq!(step(&mut cpu), 7);
    assert_eq!(cpu.pc, 0x0400);
    assert_eq!(cpu.bus.memory[0x01FD], 0x30, "BRK's frame: B set");
    assert!(!cpu.frame.non_maskable_interrupt_pending());
}

#[test]
fn brk_pushes_pc_plus_two_and_b_set() {
    let mut cpu = host(&[BRK, 0xFF]);
    cpu.s = 0xFF;
    cpu.p = 0x20;
    assert_eq!(step(&mut cpu), 7);
    assert_eq!(&cpu.bus.memory[0x01FE..0x0200], &[0x02, 0x02]);
    assert_eq!(cpu.bus.memory[0x01FD], 0x30);
    assert_eq!(cpu.pc, 0x0300);
}

#[test]
fn jam_stops_the_cpu_until_reset_and_ignores_interrupts() {
    let mut cpu = host(&[JAM]);
    cpu.p = 0x20;
    assert_eq!(step(&mut cpu), 11);
    assert!(cpu.halted());
    cpu.frame.request_non_maskable_interrupt();
    cpu.frame.request_maskable_interrupt();
    assert_eq!(step(&mut cpu), 1);
    assert_eq!(cpu.bus.accesses, vec![Access::Read(0xFFFF, 0x03)]);
    assert_eq!(cpu.pc, 0x0201);
    cpu.frame.request_reset();
    assert_eq!(step(&mut cpu), 7);
    assert!(!cpu.halted());
    assert_eq!(cpu.pc, 0x0500);
}

// `test_old_single_object_bus_gets_a_message_naming_the_new_form` cannot be said through
// the Rust interface: the Bus trait has required both `read` and `write` since the first
// commit; there is no single-object form to refuse, and a missing method is a compile
// error, not a Python `TypeError` carrying the new form's message. Nothing to port.
