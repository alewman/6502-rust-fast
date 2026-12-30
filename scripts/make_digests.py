#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Write tests/digests.txt: what 6502-python does, as one 64-bit digest a line, so that
``cargo test`` compares this crate with the reference with nothing fetched (tests/digests.rs).

    external/6502-python/.venv/bin/python scripts/make_digests.py            # write it
    external/6502-python/.venv/bin/python scripts/make_digests.py --check    # is it current?

Two kinds of line. ``6502 a9 ...``: CASES seeded cases of one opcode on one part, two steps
each, with a request or a stretched read in some bus cycle of some of them, a restored
state with any poll before others, and a host's call between the steps. ``scenario NAME
...``: the whole trace of conformance/scenarios/NAME.json. The digests hold no program and no
data of anyone's: they are computed from the reference's answers. A digest says that something
differs, not what: rungs 2 and 4 say that. JOBS is the number of processes (default: every
processor).
"""

from __future__ import annotations

import argparse
import json
import os
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

from reference_trace import records
from sixfiveohtwo import MOS6502, RP2A03, CPUState
from sixfiveohtwo.disasm import disassemble_bytes
from sixfiveohtwo.trace import step_record_to_dict

ROOT = Path(__file__).resolve().parents[1]
DIGESTS = ROOT / "tests" / "digests.txt"
CASES = 1000
M64 = (1 << 64) - 1
PARTS = {"6502": MOS6502, "rp2a03": RP2A03}


def mix(value: int) -> int:
    """splitmix64's output function: 64 well-mixed bits of ``value``."""
    value = (value + 0x9E3779B97F4A7C15) & M64
    value = ((value ^ (value >> 30)) * 0xBF58476D1CE4E5B9) & M64
    value = ((value ^ (value >> 27)) * 0x94D049BB133111EB) & M64
    return value ^ (value >> 31)


def fnv(data: bytes, digest: int = 0xCBF29CE484222325) -> int:
    """64-bit FNV-1a."""
    for byte in data:
        digest = ((digest ^ byte) * 0x100000001B3) & M64
    return digest


def flag(value: bool | None) -> int:
    return 2 if value is None else int(value)


class Host:
    """Memory that is a function of the seed and the address until it is written."""

    def __init__(self, seed: int, action: int, when: int) -> None:
        self.seed, self.action, self.when = seed, action, when
        self.written: dict[int, int] = {}
        self.log = bytearray()
        self.count = 0
        self.cpu: MOS6502 | None = None

    def peek(self, address: int) -> int:
        if address in self.written:
            return self.written[address]
        return mix(self.seed ^ (address << 40)) & 0xFF

    def act(self, reading: bool) -> None:
        cpu, now = self.cpu, self.count == self.when
        self.count += 1
        cpu.dma_stalled = False
        if not now:
            return
        if self.action == 1:
            cpu.request_maskable_interrupt()
        elif self.action == 2:
            cpu.request_non_maskable_interrupt()
        elif self.action == 3:
            cpu.clear_maskable_interrupt()
        elif self.action == 4:
            cpu.request_reset()
        elif self.action == 5 and reading:
            cpu.note_stall()
            cpu.request_maskable_interrupt()
            cpu.note_stall()
            cpu.dma_stalled = True

    def read(self, address: int) -> int:
        self.act(True)
        value = self.peek(address)
        self.log += bytes((0, address & 0xFF, address >> 8, value))
        return value

    def write(self, address: int, value: int) -> None:
        self.act(False)
        self.log += bytes((1, address & 0xFF, address >> 8, value))
        self.written[address] = value


def capture(cpu: MOS6502) -> bytes:
    s = cpu.capture_state()
    return bytes((
        s.a, s.x, s.y, s.s, s.pc & 0xFF, s.pc >> 8, s.p,
        flag(s.halted), flag(s.reset_pending), flag(s.maskable_interrupt_pending),
        flag(s.non_maskable_interrupt_pending), flag(s.polled_i),
        flag(s.polled_maskable_interrupt), flag(s.polled_non_maskable_interrupt),
        flag(s.skipped_poll),
    ))  # fmt: skip


def between(cpu: MOS6502, call: int) -> None:
    """A host's call between two steps: one of six, or none."""
    calls = (
        cpu.request_maskable_interrupt, cpu.clear_maskable_interrupt,
        cpu.request_non_maskable_interrupt, cpu.clear_non_maskable_interrupt,
        cpu.request_reset, cpu.clear_reset,
    )  # fmt: skip
    if call < 6:
        calls[call]()


def opcode_digest(part: str, opcode: int) -> int:
    digest = fnv(bytes((disassemble_bytes(bytes((opcode, 0, 0))).size,)))
    for case in range(CASES):
        seed = mix((list(PARTS).index(part) << 32) | (opcode << 16) | case)
        r = [mix(seed ^ n) for n in range(4)]
        # action 0 (nothing) in half the cases; the bus cycle it happens in
        host = Host(seed, r[2] % 10 if r[2] % 10 < 6 else 0, (r[2] >> 8) % 8)
        cpu = PARTS[part](host.read, host.write)
        host.cpu = cpu
        cpu.a, cpu.x, cpu.y, cpu.s = (r[0] >> n & 0xFF for n in (0, 8, 16, 24))
        cpu.p = (r[0] >> 32 & 0xCF) | 0x20
        cpu.pc = r[1] & 0xFFFF
        edge = r[3]  # values that carry, wrap and make zero, more often than chance does
        if edge & 7 == 0:
            cpu.pc |= 0xFFFC
        if edge & 0x70 == 0:
            cpu.pc = cpu.pc & 0xFF00 | 0xFD
        if edge & 0x700 == 0:
            cpu.a = 0
        if edge & 0x7000 == 0:
            cpu.s = 0xFF if edge & 0x8000 else 0
        if edge & 0x70000 == 0:
            cpu.request_maskable_interrupt()
        host.written[cpu.pc] = opcode
        if edge & 0x700000 == 0:
            host.written[(cpu.pc + 1) & 0xFFFF] = cpu.a
        if edge & 0x3000000 == 0:
            poll = [(r[3] >> n & 3) for n in range(32, 48, 2)]  # 0, 1, or 2 and 3 for None
            cpu.restore_state(CPUState(
                a=cpu.a, x=cpu.x, y=cpu.y, s=cpu.s, pc=cpu.pc, p=cpu.p,
                halted=poll[0] == 3, reset_pending=poll[1] == 3,
                maskable_interrupt_pending=poll[2] == 1,
                non_maskable_interrupt_pending=poll[3] == 1,
                polled_i=None if poll[4] > 1 else poll[4] == 1,
                polled_maskable_interrupt=None if poll[5] > 1 else poll[5] == 1,
                polled_non_maskable_interrupt=None if poll[6] > 1 else poll[6] == 1,
                skipped_poll=poll[7] == 3,
            ))  # fmt: skip
            host.log += capture(cpu)
            between(cpu, r[3] >> 48 & 15)
        if edge & 0xC000000 == 0:
            cpu.ane_constant, cpu.lxa_constant = r[2] >> 16 & 0xFF, r[2] >> 24 & 0xFF
        # The first step runs this opcode, or the interrupt before it; then whatever follows.
        for _ in range(2):
            host.log += bytes((cpu.step(),))
            host.log += capture(cpu)
            between(cpu, r[3] >> 52 & 15)
        digest = fnv(host.log, digest)
    return digest


def scenario_digest(path: Path) -> int:
    digest = fnv(b"")
    for record in records(path):
        value = step_record_to_dict(record)
        if value["instruction"] is not None:  # the text is the reference's own
            del value["instruction"]["mnemonic"], value["instruction"]["operands"]
        line = json.dumps(value, separators=(",", ":"), sort_keys=True) + "\n"
        digest = fnv(line.encode(), digest)
    return digest


def line(job: tuple[str, int] | Path) -> str:
    if isinstance(job, Path):
        return f"scenario {job.stem} {scenario_digest(job):016x}\n"
    return f"{job[0]} {job[1]:02x} {opcode_digest(*job):016x}\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--check", action="store_true", help="exit 1 if the file is not current")
    args = parser.parse_args()
    jobs: list = [(part, opcode) for part in PARTS for opcode in range(256)]
    jobs += sorted((ROOT / "conformance" / "scenarios").glob("*.json"))
    with ProcessPoolExecutor(int(os.environ.get("JOBS", "0")) or None) as pool:
        text = "".join(pool.map(line, jobs))
    if args.check:
        current = DIGESTS.read_text() == text
        print(f"{DIGESTS.relative_to(ROOT)} is {'current' if current else 'NOT current'}")
        return 0 if current else 1
    DIGESTS.write_text(text)
    print(f"wrote {len(jobs)} digests to {DIGESTS.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
