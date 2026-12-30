// SPDX-License-Identifier: MIT
//! Every opcode and every scenario against 6502-python, with nothing fetched.
//!
//! `digests.txt` holds digests of what the reference does, written by
//! `scripts/make_digests.py`; the cases are made here from the same seeds and
//! must give the same digests. Both files state the same recipe, so a change
//! to one is a change to both. A digest says which opcode differs, not how:
//! `scripts/rung2.sh` and `scripts/rung4.sh` say that.

use std::collections::HashMap;
use std::process::Command;

use sixfiveohtwo::trace::instruction_length;
use sixfiveohtwo::{Bus, CpuState, Frame, Mos6502};

const DIGESTS: &str = include_str!("digests.txt");
const CASES: u64 = 1000;

/// splitmix64's output function.
fn mix(value: u64) -> u64 {
    let mut v = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    v = (v ^ (v >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    v = (v ^ (v >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    v ^ (v >> 31)
}

/// 64-bit FNV-1a, continued from `digest`.
fn fnv(data: &[u8], digest: u64) -> u64 {
    data.iter().fold(digest, |d, byte| {
        (d ^ *byte as u64).wrapping_mul(0x100_0000_01B3)
    })
}
const FNV_START: u64 = 0xCBF2_9CE4_8422_2325;

/// Memory that is a function of the seed and the address until it is written.
struct Host {
    seed: u64,
    action: u64,
    when: u64,
    written: HashMap<u16, u8>,
    log: Vec<u8>,
    count: u64,
}

impl Host {
    fn act(&mut self, frame: &mut Frame, reading: bool) {
        let now = self.count == self.when;
        self.count += 1;
        frame.dma_stalled = false;
        if !now {
            return;
        }
        match self.action {
            1 => frame.request_maskable_interrupt(),
            2 => frame.request_non_maskable_interrupt(),
            3 => frame.clear_maskable_interrupt(),
            4 => frame.request_reset(),
            5 if reading => {
                frame.note_stall();
                frame.request_maskable_interrupt();
                frame.note_stall();
                frame.dma_stalled = true;
            }
            _ => {}
        }
    }
}

impl Bus for Host {
    fn read(&mut self, address: u16, frame: &mut Frame) -> u8 {
        self.act(frame, true);
        let value = match self.written.get(&address) {
            Some(value) => *value,
            None => mix(self.seed ^ ((address as u64) << 40)) as u8,
        };
        let [low, high] = address.to_le_bytes();
        self.log.extend([0, low, high, value]);
        value
    }
    fn write(&mut self, address: u16, value: u8, frame: &mut Frame) {
        self.act(frame, false);
        let [low, high] = address.to_le_bytes();
        self.log.extend([1, low, high, value]);
        self.written.insert(address, value);
    }
}

fn flag(value: Option<bool>) -> u8 {
    value.map_or(2, u8::from)
}

fn capture(cpu: &mut Mos6502<Host>) {
    let s = cpu.capture_state();
    let [low, high] = s.pc.to_le_bytes();
    cpu.bus.log.extend([
        s.a,
        s.x,
        s.y,
        s.s,
        low,
        high,
        s.p,
        s.halted as u8,
        s.reset_pending as u8,
        s.maskable_interrupt_pending as u8,
        s.non_maskable_interrupt_pending as u8,
        flag(s.polled_i),
        flag(s.polled_maskable_interrupt),
        flag(s.polled_non_maskable_interrupt),
        s.skipped_poll as u8,
    ]);
}

/// A host's call between two steps: one of six, or none.
fn between(frame: &mut Frame, call: u64) {
    match call {
        0 => frame.request_maskable_interrupt(),
        1 => frame.clear_maskable_interrupt(),
        2 => frame.request_non_maskable_interrupt(),
        3 => frame.clear_non_maskable_interrupt(),
        4 => frame.request_reset(),
        5 => frame.clear_reset(),
        _ => {}
    }
}

fn opcode_digest(rp2a03: bool, opcode: u8) -> u64 {
    let mut digest = fnv(&[instruction_length(opcode) as u8], FNV_START);
    for case in 0..CASES {
        let seed = mix(((rp2a03 as u64) << 32) | ((opcode as u64) << 16) | case);
        let r: Vec<u64> = (0..4).map(|n| mix(seed ^ n)).collect();
        let action = r[2] % 10;
        let host = Host {
            seed,
            action: if action < 6 { action } else { 0 },
            when: (r[2] >> 8) % 8,
            written: HashMap::new(),
            log: Vec::new(),
            count: 0,
        };
        let mut cpu = if rp2a03 {
            Mos6502::rp2a03(host)
        } else {
            Mos6502::new(host)
        };
        [cpu.a, cpu.x, cpu.y, cpu.s] = (r[0] as u32).to_le_bytes();
        cpu.p = ((r[0] >> 32) as u8 & 0xCF) | 0x20;
        cpu.pc = r[1] as u16;
        let edge = r[3];
        if edge & 7 == 0 {
            cpu.pc |= 0xFFFC;
        }
        if edge & 0x70 == 0 {
            cpu.pc = (cpu.pc & 0xFF00) | 0xFD;
        }
        if edge & 0x700 == 0 {
            cpu.a = 0;
        }
        if edge & 0x7000 == 0 {
            cpu.s = if edge & 0x8000 != 0 { 0xFF } else { 0 };
        }
        if edge & 0x70000 == 0 {
            cpu.frame.request_maskable_interrupt();
        }
        cpu.bus.written.insert(cpu.pc, opcode);
        if edge & 0x700000 == 0 {
            cpu.bus.written.insert(cpu.pc.wrapping_add(1), cpu.a);
        }
        if edge & 0x3000000 == 0 {
            // Each 0, 1, or 2 and 3 for None.
            let poll: Vec<u64> = (0..8).map(|n| (r[3] >> (32 + 2 * n)) & 3).collect();
            let seen = |n: usize| (poll[n] < 2).then_some(poll[n] == 1);
            let state = CpuState {
                halted: poll[0] == 3,
                reset_pending: poll[1] == 3,
                maskable_interrupt_pending: poll[2] == 1,
                non_maskable_interrupt_pending: poll[3] == 1,
                polled_i: seen(4),
                polled_maskable_interrupt: seen(5),
                polled_non_maskable_interrupt: seen(6),
                skipped_poll: poll[7] == 3,
                a: cpu.a,
                x: cpu.x,
                y: cpu.y,
                s: cpu.s,
                pc: cpu.pc,
                p: cpu.p,
            };
            [cpu.a, cpu.x, cpu.y, cpu.s, cpu.p] = [0; 5];
            cpu.pc = 0;
            cpu.restore_state(&state).unwrap();
            capture(&mut cpu);
            between(&mut cpu.frame, (r[3] >> 48) & 15);
        }
        if edge & 0xC000000 == 0 {
            cpu.ane_constant = (r[2] >> 16) as u8;
            cpu.lxa_constant = (r[2] >> 24) as u8;
        }
        for _ in 0..2 {
            let cycles = cpu.step() as u8;
            cpu.bus.log.push(cycles);
            capture(&mut cpu);
            between(&mut cpu.frame, (r[3] >> 52) & 15);
        }
        digest = fnv(&cpu.bus.log, digest);
    }
    digest
}

/// The lines of `digests.txt` whose first word is `kind`: name and digest.
fn expected(kind: &str) -> Vec<(&'static str, u64)> {
    DIGESTS
        .lines()
        .map(|line| line.split(' ').collect::<Vec<_>>())
        .filter(|words| words[0] == kind)
        .map(|words| (words[1], u64::from_str_radix(words[2], 16).unwrap()))
        .collect()
}

fn every_opcode(part: &str) {
    let expected = expected(part);
    assert_eq!(expected.len(), 256);
    let wrong: Vec<&str> = expected
        .iter()
        .filter(|(name, digest)| {
            opcode_digest(part == "rp2a03", u8::from_str_radix(name, 16).unwrap()) != *digest
        })
        .map(|(name, _)| *name)
        .collect();
    assert!(wrong.is_empty(), "{part}: opcodes that differ: {wrong:?}");
}

#[test]
fn every_opcode_on_the_6502_is_the_references() {
    every_opcode("6502");
}

#[test]
fn every_opcode_on_the_rp2a03_is_the_references() {
    every_opcode("rp2a03");
}

#[test]
fn every_scenario_is_the_references() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/conformance/scenarios");
    let files = std::fs::read_dir(folder).unwrap().count();
    let expected = expected("scenario");
    assert_eq!(expected.len(), files, "a digest for each scenario");
    for (name, digest) in expected {
        let run = Command::new(env!("CARGO_BIN_EXE_trace"))
            .arg(format!("{folder}/{name}.json"))
            .output()
            .unwrap();
        assert!(run.status.success(), "{name}: the trace program failed");
        assert_eq!(fnv(&run.stdout, FNV_START), digest, "{name} differs");
    }
}

#[test]
fn a_state_is_checked_before_it_is_restored() {
    let ram = Host {
        seed: 0,
        action: 0,
        when: 0,
        written: HashMap::new(),
        log: Vec::new(),
        count: 0,
    };
    let mut cpu = Mos6502::new(ram);
    assert_eq!(cpu.capture_state(), CpuState::default());
    for p in [0x00, 0x10, 0x30] {
        let state = CpuState {
            a: 1,
            p,
            ..CpuState::default()
        };
        assert!(cpu.restore_state(&state).is_err());
    }
    assert_eq!(cpu.capture_state(), CpuState::default(), "refused whole");
}
