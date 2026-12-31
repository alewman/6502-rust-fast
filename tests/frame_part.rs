// SPDX-License-Identifier: MIT
//! Rung 5: the frame carries a part that is not the NMOS 6502.
//!
//! `Toy` implements [`Part`] on the frame alone, as a 65C816 core would: its
//! own registers, its own `execute` (an "instruction" is a number of bus
//! cycles), its own sequences, and nothing of `Mos6502`. The tests check
//! that the frame's step and poll behave as the reference's `CPUFrame`
//! documents for any part.

use sixfiveohtwo::frame::{Frame, Part, PollFields, I, IRQ_LINE, NMI_LATCH, NO_POLL};

/// A test's event: the access it runs during, and what it does to the frame.
type Event = (u64, fn(&mut Frame));

/// What the toy did at each step, and when the test's events fire.
struct Toy {
    frame: Frame,
    p: u8,
    /// Cycles each instruction takes, all bus reads.
    length: u32,
    /// The access (counted from 0) during which `event` runs.
    event_at: Option<Event>,
    second_event_at: Option<Event>,
    accesses: u64,
    log: Vec<&'static str>,
    halt_after: Option<u32>,
    instructions: u32,
}

impl Toy {
    fn new(length: u32) -> Self {
        Toy {
            frame: Frame::default(),
            p: 0x20,
            length,
            event_at: None,
            second_event_at: None,
            accesses: 0,
            log: Vec::new(),
            halt_after: None,
            instructions: 0,
        }
    }

    /// One bus cycle, made the way the frame asks: `access()` first.
    fn cycle(&mut self) {
        self.frame.access();
        for (at, event) in [self.event_at, self.second_event_at].into_iter().flatten() {
            if at == self.accesses {
                event(&mut self.frame);
            }
        }
        self.accesses += 1;
    }
}

impl Part for Toy {
    fn frame(&self) -> &Frame {
        &self.frame
    }
    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
    fn status(&self) -> u8 {
        self.p
    }
    fn accept_reset(&mut self) -> u32 {
        self.log.push("reset");
        self.frame.reset_pending = false;
        self.frame.halted = false;
        self.frame.polled = Some(NO_POLL);
        self.frame.deferred = None;
        3
    }
    fn halted_cycle(&mut self) -> u32 {
        self.log.push("halted");
        self.cycle();
        1
    }
    fn enter_interrupt(&mut self, kind: u8) -> u32 {
        self.log.push(if kind == NMI_LATCH { "nmi" } else { "irq" });
        if kind == NMI_LATCH {
            self.frame.requests &= !NMI_LATCH;
        }
        self.p |= I;
        self.frame.polled = Some(NO_POLL);
        self.frame.deferred = None;
        5
    }
    fn execute(&mut self) -> u32 {
        self.log.push("instruction");
        for _ in 0..self.length {
            self.cycle();
        }
        self.instructions += 1;
        if Some(self.instructions) == self.halt_after {
            self.frame.halted = true;
        }
        self.length
    }
}

#[test]
fn a_request_between_steps_is_taken_at_the_next_boundary() {
    let mut toy = Toy::new(3);
    toy.step();
    toy.frame.request_maskable_interrupt();
    assert_eq!(toy.step(), 5);
    assert_eq!(toy.log, ["instruction", "irq"]);
}

#[test]
fn a_request_in_the_last_cycle_waits_one_instruction() {
    // Access 2 is the last cycle of the first three-cycle instruction.
    let mut toy = Toy::new(3);
    toy.event_at = Some((2, |frame| frame.request_maskable_interrupt()));
    toy.step();
    toy.step();
    toy.step();
    assert_eq!(toy.log, ["instruction", "instruction", "irq"]);
}

#[test]
fn a_request_before_the_last_cycle_is_polled() {
    let mut toy = Toy::new(3);
    toy.event_at = Some((1, |frame| frame.request_maskable_interrupt()));
    toy.step();
    toy.step();
    assert_eq!(toy.log, ["instruction", "irq"]);
}

#[test]
fn a_pulse_within_one_cycle_is_never_seen() {
    // Raised and dropped during the last cycle: the poll keeps the requests
    // from before the first change.
    let mut toy = Toy::new(3);
    toy.event_at = Some((2, |frame| {
        frame.request_maskable_interrupt();
        frame.clear_maskable_interrupt();
    }));
    toy.step();
    toy.step();
    toy.step();
    assert_eq!(toy.log, ["instruction", "instruction", "instruction"]);
}

#[test]
fn reset_comes_first_and_restarts_a_halted_part() {
    let mut toy = Toy::new(2);
    toy.halt_after = Some(1);
    toy.step();
    toy.step();
    toy.frame.request_non_maskable_interrupt();
    toy.frame.request_reset();
    toy.step();
    assert_eq!(toy.log, ["instruction", "halted", "reset"]);
    // Reset does not poll: one instruction runs before the NMI is taken.
    toy.step();
    toy.step();
    assert_eq!(toy.log[3..], ["instruction", "nmi"]);
}

#[test]
fn nmi_wins_over_irq_and_ignores_i() {
    let mut toy = Toy::new(2);
    toy.p |= I;
    toy.frame.request_maskable_interrupt();
    toy.frame.request_non_maskable_interrupt();
    toy.step();
    assert_eq!(toy.log, ["nmi"]);
    // I is set and the entry did not poll: the IRQ stays masked.
    toy.step();
    toy.step();
    assert_eq!(toy.log, ["nmi", "instruction", "instruction"]);
}

#[test]
fn polled_i_decides_one_boundary() {
    // A part's CLI: I cleared after the poll saw it set.
    let mut toy = Toy::new(2);
    toy.p |= I;
    toy.frame.request_maskable_interrupt();
    toy.step();
    toy.frame.polled_i = Some(I);
    toy.p &= !I;
    toy.step();
    toy.step();
    assert_eq!(toy.log, ["instruction", "instruction", "irq"]);
}

#[test]
fn every_state_that_can_be_written_down_takes_what_its_fields_say() {
    // 6502-python's test of the same name: hand-made states too. One with
    // `skipped_poll` set and a request that `polled_*` does not mention takes
    // nothing (its docs/cpu-state.md), though the core never captures one.
    let both = [false, true];
    let seen = [None, Some(false), Some(true)];
    let mut states = 0;
    for bits in 0..16 {
        let [irq, nmi, skipped, i] = [1, 2, 4, 8].map(|bit| both[usize::from(bits & bit != 0)]);
        for case in 0..27 {
            let [saw_irq, saw_nmi, saw_i] = [case % 3, case / 3 % 3, case / 9].map(|n| seen[n]);
            let state = PollFields {
                maskable_interrupt_pending: irq,
                non_maskable_interrupt_pending: nmi,
                polled_i: saw_i,
                polled_maskable_interrupt: saw_irq,
                polled_non_maskable_interrupt: saw_nmi,
                skipped_poll: skipped,
                ..PollFields::default()
            };
            let mut toy = Toy::new(2);
            toy.p = if i { 0x20 | I } else { 0x20 };
            toy.frame.restore_poll(&state);
            toy.step();
            let wanted = if skipped {
                "instruction"
            } else if saw_nmi.unwrap_or(nmi) {
                "nmi"
            } else if saw_irq.unwrap_or(irq) && !saw_i.unwrap_or(i) {
                "irq"
            } else {
                "instruction"
            };
            assert_eq!(toy.log, [wanted], "I {i}, {state:?}");
            if wanted != "nmi" {
                assert_eq!(toy.frame.polled_i, None, "I {i}, {state:?}");
            }
            states += 1;
        }
    }
    assert_eq!(states, 432);
}

#[test]
fn an_nmi_cleared_after_its_poll_is_still_taken_unless_between_steps() {
    // Access 2 is the last cycle of the three-cycle instruction, access 1 the one before.
    for (cleared_in, after) in [
        (Some(2), "nmi"),
        (Some(1), "instruction"),
        (None, "instruction"),
    ] {
        let mut toy = Toy::new(3);
        toy.event_at = Some((0, |frame| frame.request_non_maskable_interrupt()));
        if let Some(at) = cleared_in {
            toy.second_event_at = Some((at, |frame| frame.clear_non_maskable_interrupt()));
        }
        toy.step();
        if cleared_in.is_none() {
            toy.frame.clear_non_maskable_interrupt();
        }
        assert!(!toy.frame.non_maskable_interrupt_pending());
        toy.step();
        assert_eq!(
            toy.log,
            ["instruction", after],
            "cleared in access {cleared_in:?}"
        );
    }
}

#[test]
fn what_is_pending_is_what_the_host_requested_and_the_part_has_not_taken() {
    fn pending(toy: &Toy) -> (bool, bool) {
        (
            toy.frame.maskable_interrupt_pending(),
            toy.frame.non_maskable_interrupt_pending(),
        )
    }
    let mut toy = Toy::new(2);
    assert_eq!(pending(&toy), (false, false));
    toy.frame.request_maskable_interrupt();
    assert_eq!(pending(&toy), (true, false));
    toy.frame.request_non_maskable_interrupt();
    assert_eq!(pending(&toy), (true, true));
    toy.frame.clear_maskable_interrupt();
    assert_eq!(pending(&toy), (false, true));
    toy.frame.clear_non_maskable_interrupt();
    assert_eq!(pending(&toy), (false, false));
    // Taking an NMI uses its edge up; taking an IRQ leaves the level to the host.
    toy.frame.request_non_maskable_interrupt();
    toy.step();
    assert_eq!((toy.log[0], pending(&toy)), ("nmi", (false, false)));
    toy.p &= !I;
    toy.step();
    toy.frame.request_maskable_interrupt();
    toy.step();
    assert_eq!((toy.log[2], pending(&toy)), ("irq", (true, false)));
}

/// A part with an extra input, taken by overriding the boundary's choice.
struct Aborting {
    toy: Toy,
    abort: bool,
}

const ABORT: u8 = 0x08;

impl Part for Aborting {
    fn frame(&self) -> &Frame {
        &self.toy.frame
    }
    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.toy.frame
    }
    fn status(&self) -> u8 {
        self.toy.p
    }
    fn accept_reset(&mut self) -> u32 {
        self.toy.accept_reset()
    }
    fn halted_cycle(&mut self) -> u32 {
        self.toy.halted_cycle()
    }
    fn enter_interrupt(&mut self, kind: u8) -> u32 {
        if kind == ABORT {
            self.toy.log.push("abort");
            self.abort = false;
            self.toy.frame.requests &= !ABORT;
            return 4;
        }
        self.toy.enter_interrupt(kind)
    }
    fn execute(&mut self) -> u32 {
        self.toy.execute()
    }
    fn boundary_interrupt(&mut self) -> u8 {
        if self.toy.frame.requests & ABORT != 0 {
            return ABORT;
        }
        let p = self.status();
        self.frame_mut().boundary_interrupt(p)
    }
}

#[test]
fn a_part_adds_an_input_through_the_requests() {
    let mut part = Aborting {
        toy: Toy::new(2),
        abort: false,
    };
    part.step();
    let requests = part.toy.frame.requests | ABORT | IRQ_LINE;
    part.toy.frame.request(requests);
    part.abort = true;
    part.step();
    part.step();
    assert_eq!(part.toy.log, ["instruction", "abort", "irq"]);
    assert!(!part.abort);
}

#[test]
fn note_stall_keeps_the_last_two_snapshots() {
    let mut frame = Frame::default();
    frame.note_stall();
    frame.request_maskable_interrupt();
    frame.note_stall();
    assert_eq!(frame.stalled_before, Some(0));
    assert_eq!(frame.stalled, Some(IRQ_LINE));
    assert_eq!(frame.deferred, None, "a stall confirms the change");
}
