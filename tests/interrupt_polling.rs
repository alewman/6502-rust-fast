// SPDX-License-Identifier: MIT
//! When an interrupt raised from inside a bus callback is taken: the poll's timing.
//! Ported from 6502-python's `tests/test_interrupt_polling.py` (pin `5d594c2`).
//!
//! The chip polls its interrupt detectors in an instruction's last cycle, so the
//! requests that count are the ones standing at the end of the second-to-last
//! cycle (NESdev, "CPU interrupts", "Detailed interrupt behavior", which works
//! from the visual6502 transistor-level simulation). BRK and interrupt entries do
//! not poll, and the vector of BRK or an IRQ entry is chosen after its cycle 4,
//! so an NMI by then takes it over ("Interrupt hijacking").
//!
//! A board raises interrupts from inside the bus callbacks, at the cycle its
//! device changes the line, so these tests do the same: `ScriptedHost` runs an
//! action after the callback of a chosen access of the current step.
//! SingleStepTests runs one instruction from a register image and cannot see any
//! of this; the board-level judges are blargg's `cpu_interrupts_v2` and
//! AccuracyCoin (famicom-python).

use std::collections::HashMap;

use sixfiveohtwo::trace::{next_boundary, BoundaryKind};
use sixfiveohtwo::{Bus, CpuState, Frame, Mos6502};

const NOP: u8 = 0xEA;
const INX: u8 = 0xE8;
const BRK: u8 = 0x00;
const IRQ_HANDLER: u16 = 0x0300;
const NMI_HANDLER: u16 = 0x0400;

/// One bus access as the host logs it; the order is the chip's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Access {
    Read(u16, u8),
    Write(u16, u8),
}

/// What a scripted action does to the CPU's frame (in Python, the test's `cpu` methods).
#[derive(Clone, Copy)]
enum Action {
    RaiseIrq,
    ReleaseIrq,
    RaiseNmi,
}

impl Action {
    fn run(self, frame: &mut Frame) {
        match self {
            Action::RaiseIrq => frame.request_maskable_interrupt(),
            Action::ReleaseIrq => frame.clear_maskable_interrupt(),
            Action::RaiseNmi => frame.request_non_maskable_interrupt(),
        }
    }
}

/// A 64 KiB RAM host that runs `actions[k]` after the callback of the step's k-th
/// access (from 1). A read whose number is `stall_at` is stretched by four halted
/// cycles (`note_stall`), running `stall_action` in the halted cycle it names.
struct ScriptedHost {
    memory: Vec<u8>,
    accesses: Vec<Access>,
    actions: HashMap<usize, Action>,
    stall_at: Option<usize>,
    stall_action: Option<(u32, Action)>,
}

impl ScriptedHost {
    fn new(program: &[u8]) -> Self {
        let mut memory = vec![0u8; 0x10000];
        memory[0x0200..0x0300].fill(NOP);
        memory[0x0200..0x0200 + program.len()].copy_from_slice(program);
        memory[0x0300..0x0310].fill(INX);
        memory[0x0400..0x0410].fill(INX);
        memory[0xFFFA..=0xFFFF].copy_from_slice(&[0x00, 0x04, 0x00, 0x05, 0x00, 0x03]);
        ScriptedHost {
            memory,
            accesses: Vec::new(),
            actions: HashMap::new(),
            stall_at: None,
            stall_action: None,
        }
    }
}

impl Bus for ScriptedHost {
    fn read(&mut self, address: u16, frame: &mut Frame) -> u8 {
        let index = self.accesses.len() + 1;
        let value = self.memory[address as usize];
        if self.stall_at == Some(index) {
            // A four-cycle stall (a DMC DMA), the request raised in the halted cycle named.
            frame.note_stall();
            for halted in 0..4 {
                if let Some((at, action)) = self.stall_action {
                    if halted == at {
                        action.run(frame);
                    }
                }
                frame.note_stall();
            }
        }
        self.accesses.push(Access::Read(address, value));
        if let Some(&action) = self.actions.get(&index) {
            action.run(frame);
        }
        value
    }

    fn write(&mut self, address: u16, value: u8, frame: &mut Frame) {
        self.memory[address as usize] = value;
        let index = self.accesses.len() + 1;
        self.accesses.push(Access::Write(address, value));
        if let Some(&action) = self.actions.get(&index) {
            action.run(frame);
        }
    }
}

/// A CPU on a ScriptedHost: program at $0200, IRQ handler at $0300 and NMI handler at
/// $0400 (INX instructions), vectors NMI $0400, RESET $0500, IRQ $0300, S = $FF, I clear.
fn scripted(program: &[u8]) -> Mos6502<ScriptedHost> {
    let mut cpu = Mos6502::new(ScriptedHost::new(program));
    cpu.pc = 0x0200;
    cpu.s = 0xFF;
    cpu.p = 0x20; // I clear
    cpu
}

/// Step with a fresh access log; one cycle is one bus access.
fn step(cpu: &mut Mos6502<ScriptedHost>) -> u32 {
    cpu.bus.accesses.clear();
    let cycles = cpu.step();
    assert_eq!(
        cycles as usize,
        cpu.bus.accesses.len(),
        "every cycle is exactly one bus access"
    );
    cycles
}

/// Step with the step's numbered actions set (Python's `step(cycle_k=...)`).
fn step_with(cpu: &mut Mos6502<ScriptedHost>, actions: &[(usize, Action)]) -> u32 {
    cpu.bus.actions.clear();
    for &(cycle, action) in actions {
        cpu.bus.actions.insert(cycle, action);
    }
    let cycles = step(cpu);
    cpu.bus.actions.clear();
    cycles
}

/// A shape: a program at $0200, its register/memory setup, its cycles, and where the
/// next instruction is.
#[derive(Clone, Copy)]
struct Shape {
    name: &'static str,
    program: &'static [u8],
    setup: fn(&mut Mos6502<ScriptedHost>),
    cycles: u32,
    after: u16,
}

fn set_none(_: &mut Mos6502<ScriptedHost>) {}

fn set_x_20(cpu: &mut Mos6502<ScriptedHost>) {
    cpu.x = 0x20;
}

fn set_y_20_pointer_12f0(cpu: &mut Mos6502<ScriptedHost>) {
    cpu.y = 0x20;
    cpu.bus.memory[0x0010] = 0xF0;
    cpu.bus.memory[0x0011] = 0x12;
}

fn set_s_fe(cpu: &mut Mos6502<ScriptedHost>) {
    cpu.s = 0xFE;
}

fn set_rts_frame(cpu: &mut Mos6502<ScriptedHost>) {
    cpu.s = 0xFD;
    cpu.bus.memory[0x01FE] = 0x0F;
    cpu.bus.memory[0x01FF] = 0x02;
}

fn set_rti_frame(cpu: &mut Mos6502<ScriptedHost>) {
    cpu.s = 0xFC;
    cpu.bus.memory[0x01FD] = 0x20;
    cpu.bus.memory[0x01FE] = 0x10;
    cpu.bus.memory[0x01FF] = 0x02;
}

fn set_p_22(cpu: &mut Mos6502<ScriptedHost>) {
    cpu.p = 0x22;
}

fn set_z_set_across(cpu: &mut Mos6502<ScriptedHost>) {
    cpu.p = 0x22;
    cpu.bus.memory[0x01F2] = NOP;
}

/// name: (program at $0200, setup, cycles, where the next instruction is).
const SHAPES: &[Shape] = &[
    Shape {
        name: "NOP",
        program: &[NOP],
        setup: set_none,
        cycles: 2,
        after: 0x0201,
    },
    Shape {
        name: "LDA #imm",
        program: &[0xA9, 0x01],
        setup: set_none,
        cycles: 2,
        after: 0x0202,
    },
    Shape {
        name: "LDA zp",
        program: &[0xA5, 0x10],
        setup: set_none,
        cycles: 3,
        after: 0x0202,
    },
    Shape {
        name: "LDA abs",
        program: &[0xAD, 0x34, 0x12],
        setup: set_none,
        cycles: 4,
        after: 0x0203,
    },
    Shape {
        name: "LDA abs,X across a page",
        program: &[0xBD, 0xF0, 0x12],
        setup: set_x_20,
        cycles: 5,
        after: 0x0203,
    },
    Shape {
        name: "LDA (zp),Y across a page",
        program: &[0xB1, 0x10],
        setup: set_y_20_pointer_12f0,
        cycles: 6,
        after: 0x0202,
    },
    Shape {
        name: "STA abs",
        program: &[0x8D, 0x34, 0x12],
        setup: set_none,
        cycles: 4,
        after: 0x0203,
    },
    Shape {
        name: "INC abs",
        program: &[0xEE, 0x34, 0x12],
        setup: set_none,
        cycles: 6,
        after: 0x0203,
    },
    Shape {
        name: "PHA",
        program: &[0x48],
        setup: set_none,
        cycles: 3,
        after: 0x0201,
    },
    Shape {
        name: "PLA",
        program: &[0x68],
        setup: set_s_fe,
        cycles: 4,
        after: 0x0201,
    },
    Shape {
        name: "JMP abs",
        program: &[0x4C, 0x10, 0x02],
        setup: set_none,
        cycles: 3,
        after: 0x0210,
    },
    Shape {
        name: "JSR",
        program: &[0x20, 0x10, 0x02],
        setup: set_none,
        cycles: 6,
        after: 0x0210,
    },
    Shape {
        name: "RTS",
        program: &[0x60],
        setup: set_rts_frame,
        cycles: 6,
        after: 0x0210,
    },
    Shape {
        name: "RTI",
        program: &[0x40],
        setup: set_rti_frame,
        cycles: 6,
        after: 0x0210,
    },
    Shape {
        name: "BNE not taken",
        program: &[0xD0, 0x10],
        setup: set_p_22,
        cycles: 2,
        after: 0x0202,
    },
];

#[test]
fn irq_raised_by_the_penultimate_cycle_is_taken_after_this_instruction() {
    for shape in SHAPES {
        for cycle in 1..=shape.cycles as usize {
            let mut cpu = scripted(shape.program);
            (shape.setup)(&mut cpu);
            assert_eq!(
                step_with(&mut cpu, &[(cycle, Action::RaiseIrq)]),
                shape.cycles,
                "{} cycle {cycle}",
                shape.name
            );
            assert_eq!(cpu.pc, shape.after, "{} cycle {cycle}", shape.name);
            if cycle < shape.cycles as usize {
                assert_eq!(
                    step(&mut cpu),
                    7,
                    "{} cycle {cycle}: raised by the end of the second-to-last cycle",
                    shape.name
                );
                assert_eq!(cpu.pc, IRQ_HANDLER, "{} cycle {cycle}", shape.name);
            } else {
                assert_eq!(
                    step(&mut cpu),
                    2,
                    "{} cycle {cycle}: raised in the last cycle: the next instruction runs first",
                    shape.name
                );
                assert_eq!(cpu.pc, shape.after + 1, "{} cycle {cycle}", shape.name);
                assert_eq!(step(&mut cpu), 7, "{} cycle {cycle}", shape.name);
                assert_eq!(cpu.pc, IRQ_HANDLER, "{} cycle {cycle}", shape.name);
            }
        }
    }
}

#[test]
fn nmi_latched_by_the_penultimate_cycle_is_taken_after_this_instruction() {
    for shape in SHAPES {
        for cycle in 1..=shape.cycles as usize {
            let mut cpu = scripted(shape.program);
            (shape.setup)(&mut cpu);
            cpu.p |= 0x04; // I set: NMI ignores it
            let _ = step_with(&mut cpu, &[(cycle, Action::RaiseNmi)]);
            if cycle < shape.cycles as usize {
                assert_eq!(step(&mut cpu), 7, "{} cycle {cycle}", shape.name);
                assert_eq!(cpu.pc, NMI_HANDLER, "{} cycle {cycle}", shape.name);
            } else {
                assert_eq!(step(&mut cpu), 2, "{} cycle {cycle}", shape.name);
                assert_eq!(cpu.pc, shape.after + 1, "{} cycle {cycle}", shape.name);
                assert_eq!(step(&mut cpu), 7, "{} cycle {cycle}", shape.name);
                assert_eq!(cpu.pc, NMI_HANDLER, "{} cycle {cycle}", shape.name);
            }
        }
    }
}

#[test]
fn irq_seen_at_the_penultimate_cycle_is_taken_though_released_in_the_last() {
    // An instruction ending in the read that acknowledges the device: the
    // poll has already seen the line ($4015 and the APU frame IRQ on a NES).
    let mut cpu = scripted(&[0xAD, 0x34, 0x12]); // LDA abs, 4 cycles
    assert_eq!(
        step_with(&mut cpu, &[(1, Action::RaiseIrq), (4, Action::ReleaseIrq)]),
        4
    );
    assert!(!cpu.frame.maskable_interrupt_pending());
    assert_eq!(step(&mut cpu), 7);
    assert_eq!(cpu.pc, IRQ_HANDLER);
}

#[test]
fn irq_released_by_the_penultimate_cycle_is_not_taken() {
    let mut cpu = scripted(&[0xAD, 0x34, 0x12]);
    assert_eq!(
        step_with(&mut cpu, &[(1, Action::RaiseIrq), (3, Action::ReleaseIrq)]),
        4
    );
    assert_eq!(step(&mut cpu), 2); // the NOP after it; the IRQ is gone
}

#[test]
fn nmi_during_the_first_four_cycles_of_an_irq_entry_takes_it_over() {
    for cycle in 1..=4 {
        let mut cpu = scripted(&[NOP]);
        cpu.frame.request_maskable_interrupt();
        assert_eq!(step_with(&mut cpu, &[(cycle, Action::RaiseNmi)]), 7);
        assert_eq!(cpu.pc, NMI_HANDLER, "NMI at cycle {cycle}");
        assert_eq!(cpu.bus.memory[0x01FD] & 0x10, 0, "the IRQ's frame: B clear");
        assert!(!cpu.frame.non_maskable_interrupt_pending());
    }
}

#[test]
fn nmi_after_cycle_four_of_an_irq_entry_waits_for_one_handler_instruction() {
    for cycle in 5..=7 {
        let mut cpu = scripted(&[NOP]);
        cpu.frame.request_maskable_interrupt();
        assert_eq!(step_with(&mut cpu, &[(cycle, Action::RaiseNmi)]), 7);
        assert_eq!(cpu.pc, IRQ_HANDLER);
        assert_eq!(
            next_boundary(&cpu.capture_state()),
            BoundaryKind::Instruction
        );
        assert_eq!(step(&mut cpu), 2); // INX: the entry did not poll
        assert_eq!((cpu.pc, cpu.x), (IRQ_HANDLER + 1, 1));
        assert_eq!(step(&mut cpu), 7);
        assert_eq!(cpu.pc, NMI_HANDLER);
    }
}

#[test]
fn nmi_hijacks_brk_up_to_cycle_four_and_not_after() {
    for (cycle, vector) in [(3, NMI_HANDLER), (4, NMI_HANDLER), (5, IRQ_HANDLER)] {
        let mut cpu = scripted(&[BRK, 0xFF]);
        assert_eq!(step_with(&mut cpu, &[(cycle, Action::RaiseNmi)]), 7);
        assert_eq!(cpu.pc, vector, "NMI at cycle {cycle}");
        assert_ne!(cpu.bus.memory[0x01FD] & 0x10, 0, "BRK's frame: B set");
    }
}

#[test]
fn nmi_during_brks_last_cycles_waits_for_one_handler_instruction() {
    let mut cpu = scripted(&[BRK, 0xFF]);
    let _ = step_with(&mut cpu, &[(6, Action::RaiseNmi)]);
    assert_eq!(cpu.pc, IRQ_HANDLER);
    assert_eq!(step(&mut cpu), 2);
    assert_eq!(step(&mut cpu), 7);
    assert_eq!(cpu.pc, NMI_HANDLER);
}

#[test]
fn a_request_between_steps_is_taken_at_the_next_boundary() {
    let mut cpu = scripted(&[NOP]);
    let _ = step(&mut cpu);
    cpu.frame.request_maskable_interrupt();
    assert_eq!(next_boundary(&cpu.capture_state()), BoundaryKind::Irq);
    assert_eq!(step(&mut cpu), 7);
}

#[test]
fn a_request_between_steps_after_an_entry_waits_for_one_handler_instruction() {
    let mut cpu = scripted(&[NOP]);
    cpu.frame.request_maskable_interrupt();
    let _ = step(&mut cpu);
    cpu.frame.clear_maskable_interrupt();
    cpu.frame.request_non_maskable_interrupt();
    assert_eq!(step(&mut cpu), 2); // the IRQ handler's first INX
    assert_eq!(step(&mut cpu), 7);
    assert_eq!(cpu.pc, NMI_HANDLER);
}

#[test]
fn reset_does_not_poll() {
    let mut cpu = scripted(&[]);
    cpu.frame.request_reset();
    let _ = step_with(&mut cpu, &[(2, Action::RaiseNmi)]);
    assert_eq!(cpu.pc, 0x0500);
    cpu.bus.memory[0x0500] = NOP;
    assert_eq!(step(&mut cpu), 2);
    assert_eq!(step(&mut cpu), 7);
    assert_eq!(cpu.pc, NMI_HANDLER);
}

#[test]
fn capture_and_restore_carry_a_request_the_poll_has_not_seen() {
    let mut cpu = scripted(&[NOP, NOP]);
    let _ = step_with(&mut cpu, &[(2, Action::RaiseIrq)]); // in NOP's last cycle
    let state = cpu.capture_state();
    assert!(state.maskable_interrupt_pending);
    assert_eq!(state.polled_maskable_interrupt, Some(false));
    assert_eq!(next_boundary(&state), BoundaryKind::Instruction);

    let mut other = scripted(&[NOP, NOP]);
    other.restore_state(&state).unwrap();
    assert_eq!(other.capture_state(), state);
    assert_eq!(step(&mut other), 2);
    assert_eq!(step(&mut other), 7);
}

#[test]
fn capture_and_restore_carry_a_skipped_poll() {
    let mut cpu = scripted(&[NOP]);
    cpu.frame.request_maskable_interrupt();
    let _ = step(&mut cpu);
    cpu.frame.clear_maskable_interrupt();
    let state = cpu.capture_state();
    assert!(state.skipped_poll);
    let mut other = scripted(&[NOP]);
    other.restore_state(&state).unwrap();
    other.frame.request_non_maskable_interrupt();
    assert_eq!(
        next_boundary(&other.capture_state()),
        BoundaryKind::Instruction
    );
    assert_eq!(step(&mut other), 2);
    // docs/cpu-state.md: a state whose skipped_poll is set takes nothing at the next boundary.
    // The captured states above always mask the pending request in their polled_* fields, so
    // hand-made is the only way next_boundary sees the rule itself (the core never captures one).
    let hand_made = CpuState {
        p: 0x20,
        skipped_poll: true,
        non_maskable_interrupt_pending: true,
        ..CpuState::default()
    };
    assert_eq!(next_boundary(&hand_made), BoundaryKind::Instruction);
}

#[test]
fn a_default_state_takes_its_requests_at_the_next_boundary() {
    let mut cpu = scripted(&[NOP]);
    let state = CpuState {
        pc: 0x0200,
        p: 0x20,
        maskable_interrupt_pending: true,
        ..CpuState::default()
    };
    cpu.restore_state(&state).unwrap();
    assert_eq!(step(&mut cpu), 7);
}

/// A transparent Bus wrapper (a debug session's tracking), forwarding every access and
/// counting the reads: the sampling must not depend on how the host's bus is wrapped.
struct Session {
    host: ScriptedHost,
    reads: usize,
}

impl Bus for Session {
    fn read(&mut self, address: u16, frame: &mut Frame) -> u8 {
        self.reads += 1;
        self.host.read(address, frame)
    }

    fn write(&mut self, address: u16, value: u8, frame: &mut Frame) {
        self.host.write(address, value, frame);
    }
}

fn step_session(cpu: &mut Mos6502<Session>) -> u32 {
    cpu.bus.host.accesses.clear();
    let cycles = cpu.step();
    assert_eq!(cycles as usize, cpu.bus.host.accesses.len());
    cycles
}

#[test]
fn replacing_the_bus_callables_keeps_the_sampling() {
    // The Python test wraps `cpu.read_byte` in a DebugSession; here the bus is the
    // trait's object, so the same wrapper is a Bus that forwards to the ScriptedHost.
    let mut cpu = Mos6502::new(Session {
        host: ScriptedHost::new(&[NOP, NOP]),
        reads: 0,
    });
    cpu.pc = 0x0200;
    cpu.s = 0xFF;
    cpu.p = 0x20;
    cpu.bus.host.actions.insert(2, Action::RaiseIrq);
    assert_eq!(step_session(&mut cpu), 2);
    assert_eq!(
        step_session(&mut cpu),
        2,
        "still the last cycle: one more instruction first"
    );
    assert_eq!(step_session(&mut cpu), 7);
    assert!(cpu.bus.reads >= 4);
}

// Branches poll at the end of cycle 1, and a taken one that crosses a page
// also at the end of cycle 3; seen at either, the interrupt is taken (NESdev,
// "Branch instructions and interrupts"). blargg's 5-branch_delays_irq and
// AccuracyCoin's "Interrupt Flag Latency" judge this on a board.
const BNE_SAME_PAGE: &[u8] = &[0xD0, 0x10]; // p=$20: Z clear: taken, to $0212
const BNE_ACROSS: &[u8] = &[0xD0, 0xF0]; // p=$20: back across to $01F2

#[test]
fn a_taken_branch_on_the_same_page_polls_only_at_the_end_of_cycle_1() {
    for (cycle, taken_after) in [(1usize, true), (2, false), (3, false)] {
        let mut cpu = scripted(BNE_SAME_PAGE);
        cpu.p = 0x20;
        assert_eq!(step_with(&mut cpu, &[(cycle, Action::RaiseIrq)]), 3);
        assert_eq!(cpu.pc, 0x0212);
        if taken_after {
            assert_eq!(step(&mut cpu), 7);
        } else {
            assert_eq!(
                step(&mut cpu),
                2,
                "the branch delays the IRQ by one instruction"
            );
            assert_eq!(step(&mut cpu), 7);
        }
        assert_eq!(cpu.pc, IRQ_HANDLER);
    }
}

#[test]
fn a_taken_branch_across_a_page_polls_at_the_end_of_cycle_1_or_3() {
    for (cycle, taken_after) in [(1usize, true), (2, true), (3, true), (4, false)] {
        let mut cpu = scripted(BNE_ACROSS);
        cpu.p = 0x20;
        cpu.bus.memory[0x01F2] = NOP;
        assert_eq!(step_with(&mut cpu, &[(cycle, Action::RaiseIrq)]), 4);
        assert_eq!(cpu.pc, 0x01F2);
        assert_eq!(step(&mut cpu), if taken_after { 7 } else { 2 });
    }
}

#[test]
fn an_irq_seen_only_at_cycle_1_of_a_branch_across_a_page_is_taken() {
    let mut cpu = scripted(BNE_ACROSS);
    cpu.p = 0x20;
    cpu.bus.memory[0x01F2] = NOP;
    assert_eq!(
        step_with(&mut cpu, &[(1, Action::RaiseIrq), (2, Action::ReleaseIrq)]),
        4
    );
    assert_eq!(
        step(&mut cpu),
        7,
        "detected at the first polling point only"
    );
}

#[test]
fn an_irq_released_in_cycle_2_of_a_same_page_branch_is_still_taken() {
    let mut cpu = scripted(BNE_SAME_PAGE);
    cpu.p = 0x20;
    assert_eq!(
        step_with(&mut cpu, &[(1, Action::RaiseIrq), (2, Action::ReleaseIrq)]),
        3
    );
    assert_eq!(step(&mut cpu), 7);
}

#[test]
fn an_nmi_in_cycle_2_of_a_same_page_branch_waits_one_instruction() {
    let mut cpu = scripted(BNE_SAME_PAGE);
    cpu.p = 0x20 | 0x04;
    let _ = step_with(&mut cpu, &[(2, Action::RaiseNmi)]);
    assert_eq!(step(&mut cpu), 2);
    assert_eq!(cpu.pc, 0x0212 + 1);
    assert_eq!(step(&mut cpu), 7);
    assert_eq!(cpu.pc, NMI_HANDLER);
}

/// The shapes whose reads are each stalled in turn, with two taken branches added.
fn stall_shapes() -> Vec<Shape> {
    let mut shapes = SHAPES.to_vec();
    shapes.push(Shape {
        name: "BEQ taken",
        program: &[0xF0, 0x10],
        setup: set_p_22,
        cycles: 3,
        after: 0x0212,
    });
    shapes.push(Shape {
        name: "BEQ taken across a page",
        program: &[0xF0, 0xF0],
        setup: set_z_set_across,
        cycles: 4,
        after: 0x01F2,
    });
    shapes
}

#[test]
fn nmi_latched_during_a_stalled_read_is_taken_after_this_instruction() {
    // perfect6502 with RDY held low for four cycles: an NMI that falls while
    // the chip is halted is taken at the next boundary whichever read was
    // stalled, the last one and a taken branch's included.
    for shape in stall_shapes() {
        let mut probe = scripted(shape.program);
        (shape.setup)(&mut probe);
        let _ = step(&mut probe);
        let read_cycles: Vec<usize> = probe
            .bus
            .accesses
            .iter()
            .enumerate()
            .filter(|(_, access)| matches!(access, Access::Read(..)))
            .map(|(index, _)| index + 1)
            .collect();
        for cycle in read_cycles {
            let mut cpu = scripted(shape.program);
            (shape.setup)(&mut cpu);
            cpu.bus.stall_at = Some(cycle);
            cpu.bus.stall_action = Some((1, Action::RaiseNmi));
            assert_eq!(step(&mut cpu), shape.cycles, "{} cycle {cycle}", shape.name);
            assert_eq!(cpu.pc, shape.after, "{} cycle {cycle}", shape.name);
            assert_eq!(step(&mut cpu), 7, "{} cycle {cycle}", shape.name);
            assert_eq!(cpu.pc, NMI_HANDLER, "{} cycle {cycle}", shape.name);
        }
    }
}

#[test]
fn a_taken_branch_ignores_a_request_raised_in_the_last_cycle_of_its_next_read_stall() {
    // AccuracyCoin "Interrupt flag latency" test A (its hardware answer key):
    // a DMC DMA stalls the taken branch's third cycle and raises the DMC IRQ
    // in its last cycle; the IRQ waits for the next instruction. perfect6502
    // agrees for an NMI (in the last halted cycle of that read: not polled).
    let mut cpu = scripted(&[0xF0, 0x10]); // BEQ taken
    cpu.p = 0x22;
    cpu.bus.stall_at = Some(3); // the next-opcode read
    cpu.bus.stall_action = Some((3, Action::RaiseIrq));
    assert_eq!(step(&mut cpu), 3);
    assert_eq!(cpu.pc, 0x0212);
    assert_eq!(step(&mut cpu), 2, "the next instruction runs first");
    assert_eq!(step(&mut cpu), 7);
    assert_eq!(cpu.pc, IRQ_HANDLER);
}
