// SPDX-License-Identifier: MIT
//! The lockstep against 6502-rust itself (the fork's own gate, beside the
//! rungs inherited from 6502-rust, which compare with 6502-python).
//!
//!     reflock [--jobs N] [--random N] [--steps N] [--dormann DIR] [--quick]
//!
//! Both crates run in one process, each on its own copy of a scripted host,
//! stepped side by side. After every step the two must agree on the cycles
//! returned, every bus access in order (read or write, address, value, and
//! the whole frame as the bus callback saw it, since a host may read the
//! frame's public fields), every register and `CpuState`, and the frame.
//!
//! The host's script is a seeded generator, the same on both sides: inside
//! bus callbacks it raises and drops IRQ and NMI (sometimes twice in one
//! cycle), stretches reads with `note_stall` (requests raised in the halted
//! cycles) and sets or clears `dma_stalled`; between steps it requests and
//! cancels resets, changes requests, round-trips the state
//! (`capture_state`, `restore_state`) and moves the state into a fresh CPU,
//! each side loading the *other* side's captured state (save states
//! interchangeable both ways).
//!
//! The cases:
//! - `random-N`: 64 KB of random bytes (most JAMs turned to NOPs so programs
//!   run; the rest halt and a reset restarts them), random registers and
//!   chip constants, either part, the full script;
//! - `nes-N`: the bench's NES-shaped frame loop under the full script;
//! - `dormann-functional/decimal-{6502,rp2a03}[-stalls]`: Klaus Dormann's
//!   programs to their traps, plain and with stalls and `dma_stalled`
//!   (no interrupts: the programs do not expect them).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

#[path = "../../../bench/nes_program.rs"]
mod nes_program;

/// What one bus callback saw: kind (0 read, 1 write), address, value, and the
/// frame's public fields as the callback found them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Access {
    write: bool,
    address: u16,
    value: u8,
    frame: FrameView,
}

/// Every public field of `Frame` the reference pin `1a7e134` has, in
/// declaration order. `halted_address` (6502-python a55e10f, added to this
/// fork after the fork point) is not here: the reference has no such field,
/// and no host repeats a read at it in the scripted cases; its values are
/// held by `tests/halted_address.rs` instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
struct FrameView {
    reset_pending: bool,
    requests: u8,
    polled: Option<u8>,
    deferred: Option<u8>,
    stalled: Option<u8>,
    stalled_before: Option<u8>,
    polled_i: Option<u8>,
    halted: bool,
    dma_stalled: bool,
}

/// Every field of `CpuState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct StateView(
    u8,
    u8,
    u8,
    u8,
    u16,
    u8,
    bool,
    bool,
    bool,
    bool,
    Option<bool>,
    Option<bool>,
    Option<bool>,
    bool,
);

/// The script's rates, in 1/65536 per opportunity.
#[derive(Clone, Copy, Debug)]
struct Rates {
    irq: u32,
    nmi: u32,
    nmi_clear: u32,
    stall: u32,
    pair: u32,
    reset: u32,
    between: u32,
    roundtrip: u32,
    transplant: u32,
}

const QUIET: Rates = Rates {
    irq: 0,
    nmi: 0,
    nmi_clear: 0,
    stall: 0,
    pair: 0,
    reset: 0,
    between: 0,
    roundtrip: 0,
    transplant: 0,
};

/// splitmix64: a 64-bit generator, host-side only.
#[derive(Clone)]
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn chance(&mut self, rate: u32) -> bool {
        rate != 0 && ((self.next() & 0xFFFF) as u32) < rate
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// The scripted host, the same on both sides; `log` is this step's accesses.
#[derive(Clone)]
struct Script {
    memory: Box<[u8; 0x10000]>,
    rng: Rng,
    rates: Rates,
    log: Vec<Access>,
    /// Stalls only (Dormann with stalls): clear dma_stalled on every unstalled read.
    accesses: u64,
}

/// A host action on the frame.
#[derive(Clone, Copy, Debug)]
enum Action {
    Irq,
    IrqClear,
    Nmi,
    NmiClear,
}

impl Script {
    fn new(memory: Box<[u8; 0x10000]>, seed: u64, rates: Rates) -> Self {
        Script {
            memory,
            rng: Rng(seed ^ 0xD1B5_4A32_D192_ED03),
            rates,
            log: Vec::with_capacity(64),
            accesses: 0,
        }
    }

    /// The request changes this callback makes, in order.
    fn changes(&mut self, out: &mut Vec<Action>) {
        let r = self.rates;
        let n = if self.rng.chance(r.pair) { 2 } else { 1 };
        for _ in 0..n {
            if self.rng.chance(r.irq) {
                out.push(if self.rng.next() & 1 == 0 {
                    Action::Irq
                } else {
                    Action::IrqClear
                });
            }
            if self.rng.chance(r.nmi) {
                out.push(Action::Nmi);
            }
            if self.rng.chance(r.nmi_clear) {
                out.push(Action::NmiClear);
            }
        }
    }
}

macro_rules! side {
    ($module:ident, $krate:ident) => {
        mod $module {
            use super::{Access, Action, FrameView, Script, StateView};
            pub use $krate::{Bus, CpuState, Frame, Mos6502};

            pub struct Host(pub Script);

            pub fn view(f: &Frame) -> FrameView {
                FrameView {
                    reset_pending: f.reset_pending,
                    requests: f.requests,
                    polled: f.polled,
                    deferred: f.deferred,
                    stalled: f.stalled,
                    stalled_before: f.stalled_before,
                    polled_i: f.polled_i,
                    halted: f.halted,
                    dma_stalled: f.dma_stalled,
                }
            }

            pub fn state_view(s: &CpuState) -> StateView {
                StateView(
                    s.a,
                    s.x,
                    s.y,
                    s.s,
                    s.pc,
                    s.p,
                    s.halted,
                    s.reset_pending,
                    s.maskable_interrupt_pending,
                    s.non_maskable_interrupt_pending,
                    s.polled_i,
                    s.polled_maskable_interrupt,
                    s.polled_non_maskable_interrupt,
                    s.skipped_poll,
                )
            }

            pub fn state_from(v: StateView) -> CpuState {
                CpuState {
                    a: v.0,
                    x: v.1,
                    y: v.2,
                    s: v.3,
                    pc: v.4,
                    p: v.5,
                    halted: v.6,
                    reset_pending: v.7,
                    maskable_interrupt_pending: v.8,
                    non_maskable_interrupt_pending: v.9,
                    polled_i: v.10,
                    polled_maskable_interrupt: v.11,
                    polled_non_maskable_interrupt: v.12,
                    skipped_poll: v.13,
                }
            }

            pub fn act(frame: &mut Frame, action: Action) {
                match action {
                    Action::Irq => frame.request_maskable_interrupt(),
                    Action::IrqClear => frame.clear_maskable_interrupt(),
                    Action::Nmi => frame.request_non_maskable_interrupt(),
                    Action::NmiClear => frame.clear_non_maskable_interrupt(),
                }
            }

            impl Bus for Host {
                fn read(&mut self, address: u16, frame: &mut Frame) -> u8 {
                    let s = &mut self.0;
                    s.accesses += 1;
                    let mut actions = Vec::new();
                    s.changes(&mut actions);
                    for a in actions.drain(..) {
                        act(frame, a);
                    }
                    if s.rng.chance(s.rates.stall) {
                        let halted = 1 + s.rng.below(4);
                        frame.note_stall();
                        for _ in 0..halted {
                            s.changes(&mut actions);
                            for a in actions.drain(..) {
                                act(frame, a);
                            }
                            frame.note_stall();
                        }
                        frame.dma_stalled = true;
                    } else if s.rates.stall != 0 {
                        frame.dma_stalled = false;
                    }
                    let value = s.memory[address as usize];
                    s.log.push(Access {
                        write: false,
                        address,
                        value,
                        frame: view(frame),
                    });
                    value
                }

                fn write(&mut self, address: u16, value: u8, frame: &mut Frame) {
                    let s = &mut self.0;
                    s.accesses += 1;
                    s.log.push(Access {
                        write: true,
                        address,
                        value,
                        frame: view(frame),
                    });
                    let mut actions = Vec::new();
                    s.changes(&mut actions);
                    for a in actions.drain(..) {
                        act(frame, a);
                    }
                    s.memory[address as usize] = value;
                }
            }

            pub fn cpu(script: Script, rp2a03: bool, ane: u8, lxa: u8) -> Mos6502<Host> {
                let mut cpu = if rp2a03 {
                    Mos6502::rp2a03(Host(script))
                } else {
                    Mos6502::new(Host(script))
                };
                cpu.ane_constant = ane;
                cpu.lxa_constant = lxa;
                cpu
            }

            /// Move the CPU's host into a fresh CPU and load `state` there.
            pub fn transplant(cpu: &mut Mos6502<Host>, rp2a03: bool, state: StateView) {
                let (ane, lxa) = (cpu.ane_constant, cpu.lxa_constant);
                let placeholder = Script::new(Box::new([0; 0x10000]), 0, super::QUIET);
                let host = std::mem::replace(&mut cpu.bus, Host(placeholder));
                let mut fresh = cpu_from(host, rp2a03, ane, lxa);
                fresh
                    .restore_state(&state_from(state))
                    .expect("a valid state");
                *cpu = fresh;
            }

            fn cpu_from(host: Host, rp2a03: bool, ane: u8, lxa: u8) -> Mos6502<Host> {
                let mut cpu = if rp2a03 {
                    Mos6502::rp2a03(host)
                } else {
                    Mos6502::new(host)
                };
                cpu.ane_constant = ane;
                cpu.lxa_constant = lxa;
                cpu
            }
        }
    };
}

side!(f, fast);
side!(r, reference);

struct Case {
    name: String,
    memory: Box<[u8; 0x10000]>,
    rp2a03: bool,
    seed: u64,
    rates: Rates,
    registers: Option<(u8, u8, u8, u8, u16, u8)>,
    reset: bool,
    ane: u8,
    lxa: u8,
    steps: u64,
    /// Stop at a `JMP *` trap (Dormann).
    trap: bool,
}

struct Outcome {
    boundaries: u64,
    accesses: u64,
    states: u64,
    /// Boundaries by kind: NMI, IRQ, reset, JAM-idle cycles.
    kinds: [u64; 4],
}

fn run(case: &Case) -> Result<Outcome, String> {
    let script = Script::new(case.memory.clone(), case.seed, case.rates);
    let mut fc = f::cpu(script.clone(), case.rp2a03, case.ane, case.lxa);
    let mut rc = r::cpu(script, case.rp2a03, case.ane, case.lxa);
    if let Some((a, x, y, s, pc, p)) = case.registers {
        fc.a = a;
        fc.x = x;
        fc.y = y;
        fc.s = s;
        fc.pc = pc;
        fc.p = p;
        rc.a = a;
        rc.x = x;
        rc.y = y;
        rc.s = s;
        rc.pc = pc;
        rc.p = p;
    }
    if case.reset {
        fc.frame.request_reset();
        rc.frame.request_reset();
    }
    // The between-steps script: its own generator, one for both sides.
    let mut host = Rng(case.seed.wrapping_mul(0x2545_F491_4F6C_DD1D) ^ 0x5851_F42D);
    let rates = case.rates;
    let (mut accesses, mut states) = (0u64, 0u64);
    let mut halted_for = 0u32;
    let mut kinds = [0u64; 4];
    let mut previous = u32::MAX;
    for step in 0..case.steps {
        if case.trap {
            if fc.pc as u32 == previous {
                return Ok(Outcome {
                    boundaries: step,
                    accesses,
                    states,
                    kinds,
                });
            }
            previous = fc.pc as u32;
        }
        // Between steps.
        if host.chance(rates.between) {
            let what = host.below(6);
            match what {
                0 => {
                    fc.frame.request_maskable_interrupt();
                    rc.frame.request_maskable_interrupt();
                }
                1 => {
                    fc.frame.clear_maskable_interrupt();
                    rc.frame.clear_maskable_interrupt();
                }
                2 => {
                    fc.frame.request_non_maskable_interrupt();
                    rc.frame.request_non_maskable_interrupt();
                }
                3 => {
                    fc.frame.clear_non_maskable_interrupt();
                    rc.frame.clear_non_maskable_interrupt();
                }
                4 => {
                    fc.frame.clear_reset();
                    rc.frame.clear_reset();
                }
                _ => {
                    let a = (
                        fc.frame.maskable_interrupt_pending(),
                        fc.frame.non_maskable_interrupt_pending(),
                    );
                    let b = (
                        rc.frame.maskable_interrupt_pending(),
                        rc.frame.non_maskable_interrupt_pending(),
                    );
                    if a != b {
                        return Err(format!("step {step}: pending queries {a:?} against {b:?}"));
                    }
                }
            }
        }
        if host.chance(rates.reset) || (halted_for > 40 && rates.reset != 0) {
            fc.frame.request_reset();
            rc.frame.request_reset();
        }
        if host.chance(rates.roundtrip) {
            let fs = fc.capture_state();
            let rs = rc.capture_state();
            fc.restore_state(&fs)
                .map_err(|e| format!("step {step}: fast restore: {e}"))?;
            rc.restore_state(&rs)
                .map_err(|e| format!("step {step}: reference restore: {e}"))?;
            states += 1;
        }
        if host.chance(rates.transplant) {
            // Each side loads the other's state, in a fresh CPU.
            let fs = f::state_view(&fc.capture_state());
            let rs = r::state_view(&rc.capture_state());
            if fs != rs {
                return Err(format!(
                    "step {step}: captured states differ\n  fast {fs:?}\n  ref  {rs:?}"
                ));
            }
            f::transplant(&mut fc, case.rp2a03, rs);
            r::transplant(&mut rc, case.rp2a03, fs);
            states += 1;
        }

        match fast::trace::next_boundary(&fc.capture_state()) {
            fast::trace::BoundaryKind::Nmi => kinds[0] += 1,
            fast::trace::BoundaryKind::Irq => kinds[1] += 1,
            fast::trace::BoundaryKind::Reset => kinds[2] += 1,
            fast::trace::BoundaryKind::JamIdle => kinds[3] += 1,
            fast::trace::BoundaryKind::Instruction => {}
        }
        let fcy = fc.step();
        let rcy = rc.step();
        let (fl, rl) = (&fc.bus.0.log, &rc.bus.0.log);
        if fl != rl {
            let n = fl.iter().zip(rl.iter()).take_while(|(a, b)| a == b).count();
            return Err(format!(
                "step {step}: bus differs at access {n} of {} / {}\n  fast {:?}\n  ref  {:?}",
                fl.len(),
                rl.len(),
                fl.get(n),
                rl.get(n)
            ));
        }
        accesses += fl.len() as u64;
        fc.bus.0.log.clear();
        rc.bus.0.log.clear();
        if fcy != rcy {
            return Err(format!("step {step}: cycles {fcy} against {rcy}"));
        }
        let (fs, rs) = (
            f::state_view(&fc.capture_state()),
            r::state_view(&rc.capture_state()),
        );
        if fs != rs {
            return Err(format!(
                "step {step}: state differs\n  fast {fs:?}\n  ref  {rs:?}"
            ));
        }
        let (ff, rf) = (f::view(&fc.frame), r::view(&rc.frame));
        if ff != rf {
            return Err(format!(
                "step {step}: frame differs\n  fast {ff:?}\n  ref  {rf:?}"
            ));
        }
        if fc.halted() != rc.halted() {
            return Err(format!("step {step}: halted() differs"));
        }
        halted_for = if fc.halted() { halted_for + 1 } else { 0 };
    }
    if case.trap {
        return Err(format!("no trap in {} steps", case.steps));
    }
    Ok(Outcome {
        boundaries: case.steps,
        accesses,
        states,
        kinds,
    })
}

const JAMS: [u8; 12] = [
    0x02, 0x12, 0x22, 0x32, 0x42, 0x52, 0x62, 0x72, 0x92, 0xB2, 0xD2, 0xF2,
];

fn full_rates(rng: &mut Rng) -> Rates {
    // Each case its own mix, from sparse to dense.
    let scale = [1u32, 4, 16, 64][rng.below(4) as usize];
    Rates {
        irq: 40 * scale,
        nmi: 15 * scale,
        nmi_clear: 4 * scale,
        stall: 60 * scale,
        pair: 8000,
        reset: 6,
        between: 2000,
        roundtrip: 300,
        transplant: 200,
    }
}

fn random_case(i: u64, steps: u64) -> Case {
    let mut rng = Rng(0xC0FF_EE00 + i);
    let mut memory = Box::new([0u8; 0x10000]);
    for chunk in memory.chunks_mut(8) {
        let word = rng.next().to_le_bytes();
        chunk.copy_from_slice(&word);
    }
    for b in memory.iter_mut() {
        if JAMS.contains(b) && rng.below(16) != 0 {
            *b = 0xEA;
        }
    }
    let rates = full_rates(&mut rng);
    let v = rng.next();
    Case {
        name: format!("random-{i}"),
        memory,
        rp2a03: v & 1 != 0,
        seed: rng.next(),
        rates,
        registers: Some((
            (v >> 8) as u8,
            (v >> 16) as u8,
            (v >> 24) as u8,
            (v >> 32) as u8,
            (v >> 40) as u16,
            (((v >> 56) as u8) | 0x20) & !0x10,
        )),
        reset: v & 2 != 0,
        ane: [0xEE, 0xFF, 0x00, 0xEF][(v >> 2) as usize & 3],
        lxa: [0xEE, 0xFF, 0x00, 0xEF][(v >> 4) as usize & 3],
        steps,
        trap: false,
    }
}

fn nes_case(i: u64, steps: u64) -> Case {
    use nes_program::*;
    let mut rng = Rng(0xBEEF_0000 + i);
    let mut memory = Box::new([0u8; 0x10000]);
    memory[0x8000..0x8000 + NES_PROGRAM.len()].copy_from_slice(NES_PROGRAM);
    memory[0x8040..0x8040 + NES_SUB.len()].copy_from_slice(NES_SUB);
    memory[0x8080..0x8080 + NES_NMI.len()].copy_from_slice(NES_NMI);
    memory[0x80C0..0x80C0 + NES_IRQ.len()].copy_from_slice(NES_IRQ);
    for b in memory[0x0300..0x0500].iter_mut() {
        *b = rng.next() as u8;
    }
    memory[0x21] = 0x04;
    memory[0xFFFA..].copy_from_slice(&[0x80, 0x80, 0x00, 0x80, 0xC0, 0x80]);
    let mut rates = full_rates(&mut rng);
    rates.reset = 1;
    Case {
        name: format!("nes-{i}"),
        memory,
        rp2a03: i % 2 == 0,
        seed: rng.next(),
        rates,
        registers: None,
        reset: true,
        ane: 0xEE,
        lxa: 0xEE,
        steps,
        trap: false,
    }
}

fn dormann_cases(dir: &str) -> Vec<Case> {
    let mut cases = Vec::new();
    for (name, file) in [
        ("functional", "bin_files/6502_functional_test.bin"),
        ("decimal", "6502_decimal_test.bin"),
    ] {
        let path = format!("{dir}/{file}");
        let image = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        for rp2a03 in [false, true] {
            for stalls in [false, true] {
                let mut memory = Box::new([0u8; 0x10000]);
                memory[..image.len()].copy_from_slice(&image);
                let mut rates = QUIET;
                if stalls {
                    rates.stall = 300;
                }
                // The functional test traps at its decimal section on the RP2A03
                // (no decimal mode): that trap ends the case.
                cases.push(Case {
                    name: format!(
                        "dormann-{name}-{}{}",
                        if rp2a03 { "rp2a03" } else { "6502" },
                        if stalls { "-stalls" } else { "" }
                    ),
                    memory,
                    rp2a03,
                    seed: 7,
                    rates,
                    registers: Some((0, 0, 0, 0xFF, 0x0400, 0x24)),
                    reset: false,
                    ane: 0xEE,
                    lxa: 0xEE,
                    steps: 40_000_000,
                    trap: true,
                });
            }
        }
    }
    cases
}

fn main() {
    let mut jobs = 4usize;
    let mut random = 2000u64;
    let mut nes = 100u64;
    let mut steps = 50_000u64;
    let mut dormann: Option<String> = None;
    let mut only: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| panic!("{arg} needs a value"));
        match arg.as_str() {
            "--jobs" => jobs = value().parse().unwrap(),
            "--random" => random = value().parse().unwrap(),
            "--nes" => nes = value().parse().unwrap(),
            "--steps" => steps = value().parse().unwrap(),
            "--dormann" => dormann = Some(value()),
            "--only" => only = Some(value()),
            "--quick" => {
                random = 60;
                nes = 6;
                steps = 20_000;
            }
            other => panic!("unknown argument {other}"),
        }
    }
    let mut cases: Vec<Case> = Vec::new();
    if let Some(dir) = &dormann {
        cases.extend(dormann_cases(dir));
    }
    cases.extend((0..nes).map(|i| nes_case(i, steps * 4)));
    cases.extend((0..random).map(|i| random_case(i, steps)));
    if let Some(only) = &only {
        cases.retain(|c| &c.name == only);
    }
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, Result<Outcome, String>)>> = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..jobs.max(1) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= cases.len() {
                    break;
                }
                let outcome = run(&cases[i]);
                if let Err(e) = &outcome {
                    eprintln!("{}: DIFFERS: {e}", cases[i].name);
                }
                results.lock().unwrap().push((i, outcome));
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|(i, _)| *i);
    let (mut same, mut boundaries, mut accesses, mut states) = (0, 0u64, 0u64, 0u64);
    let mut kinds = [0u64; 4];
    for (i, outcome) in &results {
        match outcome {
            Ok(o) => {
                same += 1;
                boundaries += o.boundaries;
                accesses += o.accesses;
                states += o.states;
                for k in 0..4 {
                    kinds[k] += o.kinds[k];
                }
                if cases[*i].name.starts_with("dormann") {
                    println!("{}: identical, {} boundaries", cases[*i].name, o.boundaries);
                }
            }
            Err(e) => println!("{}: DIFFERS: {e}", cases[*i].name),
        }
    }
    println!(
        "{same} of {} cases identical; {boundaries} boundaries ({} NMIs, {} IRQs, {} resets, {} JAM cycles), \
         {accesses} bus accesses, {states} state round trips",
        cases.len(),
        kinds[0],
        kinds[1],
        kinds[2],
        kinds[3]
    );
    std::process::exit(if same == cases.len() { 0 } else { 1 });
}
