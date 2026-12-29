// SPDX-License-Identifier: MIT
//! `halted_address`: where the chip's address goes while RDY holds an indexed
//! read's first cycle. Ported from 6502-python's `tests/test_halted_address.py`.
//!
//! perfect6502 with RDY held low for 1 and for 4 cycles on every read cycle of
//! the 244 opcodes that do not stop the CPU (famicom-python's
//! `scripts/perfect6502_rdy_reads.c`, 2026-12-28): a halted read repeats its
//! own address, but for one: the read of base-page:low that comes before the
//! carry reaches the high byte. From the second cycle on the bus shows the
//! corrected address, in the 64 opcodes below. Visual 2A03 agrees for LDA and
//! STA abs,X under a real DMC DMA.

use sixfiveohtwo::{Bus, Frame, Mos6502};

const ABSOLUTE: &str = "19 1B 1C 1D 1E 1F 39 3B 3C 3D 3E 3F 59 5B 5C 5D 5E 5F 79 7B 7C 7D 7E 7F \
                        99 9B 9C 9D 9E 9F B9 BB BC BD BE BF D9 DB DC DD DE DF F9 FB FC FD FE FF";
const INDIRECT_Y: &str = "11 13 31 33 51 53 71 73 91 93 B1 B3 D1 D3 F1 F3";
const JAM: &str = "02 12 22 32 42 52 62 72 92 B2 D2 F2";

fn unhex(text: &str) -> Vec<u8> {
    let digits: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    digits
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

/// A 64 KiB RAM host that records every read with the frame's `halted_address`
/// as the callback found it, and the access's number (1-based, as the reference counts).
struct Watching {
    memory: Box<[u8; 0x10000]>,
    accesses: u32,
    seen: Vec<(u32, u16, Option<u16>)>,
}

impl Watching {
    fn new(program: &[u8]) -> Self {
        let mut memory = Box::new([0u8; 0x10000]);
        memory[0x0200..0x0200 + program.len()].copy_from_slice(program);
        Watching {
            memory,
            accesses: 0,
            seen: Vec::new(),
        }
    }
}

impl Bus for Watching {
    fn read(&mut self, address: u16, frame: &mut Frame) -> u8 {
        self.accesses += 1;
        self.seen
            .push((self.accesses, address, frame.halted_address));
        self.memory[address as usize]
    }

    fn write(&mut self, address: u16, value: u8, _frame: &mut Frame) {
        self.accesses += 1;
        self.memory[address as usize] = value;
    }
}

/// Step `opcode $02 low` with X = Y = $20: its reads that carried a halted address.
fn halted(opcode: u8, low: u8) -> Vec<(u32, u16, Option<u16>)> {
    let mut cpu = Mos6502::new(Watching::new(&[opcode, low, 0x02]));
    cpu.pc = 0x0200;
    for pointer in [low, low.wrapping_add(0x20)] {
        cpu.bus.memory[pointer as usize] = low;
        cpu.bus.memory[pointer.wrapping_add(1) as usize] = 0x02;
    }
    cpu.x = 0x20;
    cpu.y = 0x20;
    cpu.step();
    assert_eq!(cpu.frame.halted_address, None); // never left behind for the next read
    cpu.bus
        .seen
        .into_iter()
        .filter(|entry| entry.2.is_some())
        .collect()
}

#[test]
fn only_a_page_crossing_first_read_moves_on_while_halted() {
    let absolute = unhex(ABSOLUTE);
    let indirect_y = unhex(INDIRECT_Y);
    let jam = unhex(JAM);
    for opcode in 0..=255u8 {
        if jam.contains(&opcode) {
            continue;
        }
        let crossing = halted(opcode, 0xF5);
        if absolute.contains(&opcode) {
            assert_eq!(
                crossing,
                vec![(4, 0x0215, Some(0x0315))],
                "opcode {opcode:02X}"
            );
        } else if indirect_y.contains(&opcode) {
            assert_eq!(
                crossing,
                vec![(5, 0x0215, Some(0x0315))],
                "opcode {opcode:02X}"
            );
        } else {
            assert!(crossing.is_empty(), "opcode {opcode:02X}: {crossing:?}");
        }
        // Without a crossing the address, if there is a first read at all, is the same one.
        for (_, address, seen) in halted(opcode, 0x45) {
            assert_eq!(seen, Some(address), "opcode {opcode:02X}");
        }
    }
}
