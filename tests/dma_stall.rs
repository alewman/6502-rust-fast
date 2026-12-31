// SPDX-License-Identifier: MIT
//! SHA, SHX, SHY and TAS after a DMA stretches the cycle before their write.
//! Ported from 6502-python's `tests/test_dma_stall.py` (pin `5d594c2`).
//!
//! NMS p. 48 (its table): with no DMA in cycle N, the value stored is ANDed with
//! the base address's high byte plus one; with a DMA in cycle N it is the plain
//! value ("SHY becomes true STY"); across a page the address's high byte is
//! (H + 1) AND value either way. The core has no RDY input: the host says a read
//! was stretched by setting `dma_stalled` during it, and clears it on the next
//! read that was not, as famicom-python's board does. AccuracyCoin's
//! unofficial-opcode error codes 7-C (run by famicom-python) are the hardware
//! judge; these pin the rule here.

use sixfiveohtwo::{Bus, Frame, Mos6502};

/// One bus access as the host logs it: (read?, address, value).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Access {
    Read(u16, u8),
    Write(u16, u8),
}

/// A 64 KiB RAM host whose `stalled`-th access of a step (from 1) is a DMA-stretched
/// read: during it, and only then, `frame.dma_stalled` is set.
struct StallingHost {
    memory: Vec<u8>,
    accesses: Vec<Access>,
    stalled: usize,
}

impl StallingHost {
    fn new(program: &[u8], stalled: usize) -> Self {
        let mut memory = vec![0u8; 0x10000];
        memory[0x0200..0x0200 + program.len()].copy_from_slice(program);
        StallingHost {
            memory,
            accesses: Vec::new(),
            stalled,
        }
    }
}

impl Bus for StallingHost {
    fn read(&mut self, address: u16, frame: &mut Frame) -> u8 {
        let value = self.memory[address as usize];
        self.accesses.push(Access::Read(address, value));
        frame.dma_stalled = self.accesses.len() == self.stalled;
        value
    }

    fn write(&mut self, address: u16, value: u8, _frame: &mut Frame) {
        self.accesses.push(Access::Write(address, value));
        self.memory[address as usize] = value;
    }
}

fn cpu(program: &[u8], stalled: usize) -> Mos6502<StallingHost> {
    let mut cpu = Mos6502::new(StallingHost::new(program, stalled));
    cpu.pc = 0x0200;
    cpu
}

fn step(cpu: &mut Mos6502<StallingHost>) -> u32 {
    cpu.bus.accesses.clear();
    let cycles = cpu.step();
    assert_eq!(
        cycles as usize,
        cpu.bus.accesses.len(),
        "every cycle is exactly one bus access"
    );
    cycles
}

/// Run one instruction; return the (address, value) of its write.
fn store(
    program: &[u8],
    stalled: usize,
    registers: impl Fn(&mut Mos6502<StallingHost>),
) -> (u16, u8) {
    let mut cpu = cpu(program, stalled);
    registers(&mut cpu);
    let _ = step(&mut cpu);
    let writes: Vec<(u16, u8)> = cpu
        .bus
        .accesses
        .iter()
        .filter_map(|access| match access {
            Access::Write(address, value) => Some((*address, *value)),
            Access::Read(..) => None,
        })
        .collect();
    assert_eq!(writes.len(), 1);
    writes[0]
}

/// One store's program, register setup, and value before the AND.
type StoreCase = (&'static [u8], fn(&mut Mos6502<StallingHost>), u8);

#[test]
fn a_stretched_cycle_n_drops_the_and() {
    // H + 1 = $06: without a DMA, $A5 AND $06 = $04.
    let cases: [StoreCase; 4] = [
        (
            &[0x9C, 0x00, 0x05],
            |cpu| {
                cpu.x = 0x00;
                cpu.y = 0xA5;
            },
            0xA5,
        ), // SHY $0500,X
        (
            &[0x9E, 0x00, 0x05],
            |cpu| {
                cpu.y = 0x00;
                cpu.x = 0xA5;
            },
            0xA5,
        ), // SHX $0500,Y
        (
            &[0x9F, 0x00, 0x05],
            |cpu| {
                cpu.y = 0x00;
                cpu.a = 0xF5;
                cpu.x = 0xAF;
            },
            0xA5,
        ), // SHA $0500,Y
        (
            &[0x9B, 0x00, 0x05],
            |cpu| {
                cpu.y = 0x00;
                cpu.a = 0xF5;
                cpu.x = 0xAF;
            },
            0xA5,
        ), // TAS $0500,Y
    ];
    for (program, registers, value) in cases {
        assert_eq!(
            store(program, 0, registers),
            (0x0500, value & 0x06),
            "program {program:02X?}"
        );
        assert_eq!(
            store(program, 4, registers),
            (0x0500, value),
            "program {program:02X?}"
        );
    }
}

#[test]
fn sha_indirect_y_has_its_cycle_n_fifth() {
    // SHA ($10),Y with ($10) = $0500: opcode, operand, two pointer reads, the
    // dummy read (cycle N = 5), the write.
    let program = &[0x93, 0x10];
    let registers = |cpu: &mut Mos6502<StallingHost>| {
        cpu.bus.memory[0x10] = 0x00;
        cpu.bus.memory[0x11] = 0x05;
        cpu.y = 0x00;
        cpu.a = 0xF5;
        cpu.x = 0xAF;
    };
    assert_eq!(store(program, 0, registers), (0x0500, 0x04));
    assert_eq!(store(program, 4, registers), (0x0500, 0x04)); // two cycles early: nothing
    assert_eq!(store(program, 5, registers), (0x0500, 0xA5));
}

#[test]
fn across_a_page_the_address_keeps_its_and() {
    // SHX $10F0,Y with Y = $20: target $1110 crosses; (H + 1) AND X = $11 AND
    // $0F = $01 is the high byte written to either way.
    let program = &[0x9E, 0xF0, 0x10];
    let registers = |cpu: &mut Mos6502<StallingHost>| {
        cpu.x = 0x0F;
        cpu.y = 0x20;
    };
    assert_eq!(store(program, 0, registers), (0x0110, 0x01));
    assert_eq!(store(program, 4, registers), (0x0110, 0x0F));
}

#[test]
fn tas_sets_s_whatever_the_dma() {
    for stalled in [0, 4] {
        let mut cpu = cpu(&[0x9B, 0x00, 0x05], stalled);
        cpu.a = 0xF5;
        cpu.x = 0xAF;
        cpu.y = 0x00;
        let _ = step(&mut cpu);
        assert_eq!(cpu.s, 0xA5);
    }
}

#[test]
fn the_core_never_sets_it_itself() {
    let mut cpu = cpu(&[0x9C, 0x00, 0x05], 0);
    assert!(!cpu.frame.dma_stalled);
    cpu.y = 0xA5;
    let _ = step(&mut cpu);
    assert!(!cpu.frame.dma_stalled);
    assert_eq!(cpu.bus.memory[0x0500], 0x04);
}
