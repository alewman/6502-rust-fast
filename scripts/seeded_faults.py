#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""A gate that cannot fail proves nothing: build the crate with one fault at a
time and check that some rung catches each.

Each fault is one exact text replacement in a copy of ``src/``, built into its
own target directory; then the SingleStepTests sample (100 cases an opcode,
both sets), the Dormann programs, the rung-4 lockstep scenarios and the
crate's own tests (`cargo test`) run against it until one fails. A fault no
rung catches is reported as MISSED. The unchanged source and a changed comment
go first and must both pass, or nothing is concluded. Only a check that ran to
its end and said no, or a panic in the core itself, has caught a fault. A time
limit, a kill, a full disk, missing input or tests left out are NOT JUDGED; a
fault that does not build, or whose text is not in its file exactly once,
BREAKS. Neither counts as caught, and either makes the exit non-zero.
(6502-rust-fast's runner has the same rules; scripts/test_gate.py holds them.)

    seeded_faults.py --vectors DIR --dormann DIR [--python REFERENCE_PYTHON] [--work DIR] [--only NAME] [--jobs N]

One check runs at a time, and --jobs (default: JOBS, or 4) bounds what it and the build run at once.
"""

from __future__ import annotations

import argparse
import contextlib
import os
import re
import shutil
import signal
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

# name: (file, exact text, replacement)
FAULTS = {
    "branch-stall-before": (
        "control.rs",
        "            early |= before;\n",
        "            let _ = before;\n",
    ),
    "request-every-change": (
        "frame.rs",
        "        if self.deferred.is_none() {\n            self.deferred = Some(self.requests);\n        }\n        self.requests = requests;",
        "        self.deferred = Some(self.requests);\n        self.requests = requests;",
    ),
    "cli-no-delay": (
        "control.rs",
        "        self.frame.polled_i = Some(self.p & I);\n        self.p &= !I;",
        "        self.p &= !I;",
    ),
    "no-nmi-hijack": (
        "control.rs",
        "if vector != VECTOR_NMI && self.frame.requests & NMI_LATCH != 0 {",
        "if false && vector != VECTOR_NMI && self.frame.requests & NMI_LATCH != 0 {",
    ),
    "dma-ignored": (
        "undocumented.rs",
        "let stored = if self.frame.dma_stalled { value } else { anded };",
        "let stored = anded;",
    ),
    "late-change-polled": (
        "frame.rs",
        "            frame.polled = Some(deferred);\n",
        "            let _ = deferred;\n",
    ),
    "decimal-z-from-bcd": (
        "alu.rs",
        "        if total >= 0x100 {\n            p |= C;\n        }\n        return (total as u8, p);",
        "        if total >= 0x100 {\n            p |= C;\n        }\n        if total & 0xFF == 0 { p |= Z; } else { p &= !Z; }\n        return (total as u8, p);",
    ),
    "page-cross-early-only": (
        "control.rs",
        "            self.frame.deferred = Some(early | deferred);",
        "            let _ = deferred;\n            self.frame.deferred = Some(early);",
    ),
    "note-stall-no-confirm": (
        "frame.rs",
        "        if self.deferred.is_some() {\n            self.access();\n        }",
        "",
    ),
    "brk-polls": (
        "control.rs",
        "        self.frame.deferred = Some(NO_POLL);\n    }",
        "    }",
    ),
    # A hand-made state's skipped_poll (6502-python's 8f97d97): only a restored state shows it.
    "skipped-poll-ignored": (
        "frame.rs",
        "                if polled & NO_POLL != 0 {\n",
        "                if false {\n",
    ),
    # halted_address (6502-python's a55e10f): caught by tests/halted_address.rs.
    "halted-address-never-set": (
        "core.rs",
        "            self.frame.halted_address = Some(address);\n            self.read((base & 0xFF00) | (address & 0xFF));\n",
        "            self.read((base & 0xFF00) | (address & 0xFF));\n",
    ),
    "halted-address-not-cleared": (
        "core.rs",
        "            self.frame.halted_address = None;\n",
        "",
    ),
    "halted-address-uncorrected": (
        "core.rs",
        "            self.frame.halted_address = Some(address);\n",
        "            self.frame.halted_address = Some((base & 0xFF00) | (address & 0xFF));\n",
    ),
    # The forty tests of 6502-python's test_interrupt_polling.py, test_interrupts.py and
    # test_dma_stall.py (2026-12-31): one fault per group, which only its new test sees.
    # next_boundary's skipped_poll (tests/interrupt_polling.rs, hand-made state: docs/cpu-state.md).
    "next-boundary-ignores-skipped-poll": (
        "trace.rs",
        "    if state.skipped_poll {\n        return BoundaryKind::Instruction;\n    }\n",
        "",
    ),
    # Mos6502::halted() (tests/interrupts.rs): no other test reads the query.
    "halted-query-false": (
        "cpu.rs",
        "    pub fn halted(&self) -> bool {\n        self.frame.halted\n    }\n",
        "    pub fn halted(&self) -> bool {\n        false\n    }\n",
    ),
    # dma_stalled is the host's flag, not in CpuState (tests/dma_stall.rs): the core sets it.
    "dma-flag-set-by-core": (
        "undocumented.rs",
        "        let stored = if self.frame.dma_stalled { value } else { anded };\n        self.write(address, stored);\n",
        "        let stored = if self.frame.dma_stalled { value } else { anded };\n        self.write(address, stored);\n        self.frame.dma_stalled = true;\n",
    ),
}


CONTROL = "control"
SELF_TEST = "comment-only"  # a fault that is none: the gate must miss it
LIMIT_FACTOR, LIMIT_FLOOR = 10, 60.0  # a check's time limit: times its time on the unchanged copy
FIRST_LIMIT = 3600.0  # for a build, and for each check on the unchanged copy

# What a check prints when it ran to its end: all of it passed (exit 0), or it says no.
PASSED = {
    "SingleStepTests sample": r"^6502: 25600 passed, 0 failed / 25600 cases\nnes6502: 25600 passed, 0 failed / 25600 cases$",
    "Dormann": r"^functional: .*\(success\)\ndecimal: .* ERROR = 0 \(success\)$",
    "lockstep scenarios": r"^11 of 11 scenarios identical$",
    # Some test ran, and none was left out.
    "cargo test": r"\A(?!(?s:.*) [1-9]\d* ignored)(?s:.*)^test result: ok\. [1-9]\d* passed; 0 failed",
}
SAID_NO = {
    "SingleStepTests sample": (1, r"^6502: \d+ passed, \d+ failed / 25600 cases\n(?s:.*)^nes6502: \d+ passed, \d+ failed / 25600 cases$"),
    "Dormann": (1, r"^functional: .*\ndecimal: .*ERROR = |no trap within "),
    "lockstep scenarios": (1, r"^\S+: \{$"),  # a divergence, not "failed" or "wrote N boundaries"
    # A test's own assertion, but not the one that says a program did not end well.
    "cargo test": (101, r"panicked at .*\n(?!.*the trace program failed)(?s:.*)^test result: FAILED"),
}
# Signs that the machine, not the code, ended it.
NO_JUDGE = r"No space left|os error 28|[Cc]annot allocate memory|memory allocation of|signal: |\(exit -"


def verdict(check: str, code: int, output: str, tree: Path) -> str:
    """"pass", "fail" (it ran to its end and says no) or why it judged nothing."""
    if code == 0:
        return "pass" if re.search(PASSED[check], output, re.MULTILINE) else "exit 0 without its whole count"
    trouble = re.search(NO_JUDGE, output)
    if trouble or code < 0:
        return f"exit {code}: {trouble.group() if trouble else 'killed'}"
    wanted, no = SAID_NO[check]
    if code in (wanted, 101) and re.search(no, output, re.MULTILINE):
        return "fail"
    core = "|".join(p.stem for p in (ROOT / "src").glob("*.rs"))
    if code in (1, 101) and re.search(rf"panicked at (?:{re.escape(str(tree))}/)?src/(?:{core})\.rs:", output):
        return "fail"
    return f"exit {code}: {' '.join(output.split())[-300:]}"


def run(command: list[str], limit: float) -> tuple[int | None, str, float]:
    """The exit code (None: past its time limit), the output, the seconds. In a process
    group of its own, and nothing of it is left when this returns."""
    began = time.monotonic()
    code, output = None, ""
    with subprocess.Popen(["nice", *command], stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                          text=True, errors="replace", start_new_session=True) as process:  # fmt: skip
        try:
            output, _ = process.communicate(timeout=limit)
            code = process.returncode
        except subprocess.TimeoutExpired:
            pass
        finally:
            with contextlib.suppress(ProcessLookupError):
                os.killpg(process.pid, signal.SIGKILL)
    return code, output, time.monotonic() - began


def plant(tree: Path, file: str | None, old: str, new: str) -> bool:
    """A fresh copy of the crate with the fault in it; False if its text is not there once."""
    if tree.exists():
        shutil.rmtree(tree)
    for folder in ("src", "tests", "conformance"):
        shutil.copytree(ROOT / folder, tree / folder, copy_function=shutil.copyfile)
    for name in ("Cargo.toml", "Cargo.lock"):
        shutil.copyfile(ROOT / name, tree / name)  # (new file times: cargo goes by them)
    if file is None:
        return True
    source = tree / "src" / file
    text = source.read_text()
    if text.count(old) != 1:
        return False
    source.write_text(text.replace(old, new))
    return True


def build(tree: Path, target: Path, jobs: int) -> str:
    """"" when everything built, or the verdict."""
    for name in ("sst", "dormann", "trace"):  # never judge an earlier build
        (target / "release" / name).unlink(missing_ok=True)
    cargo = ["-j", str(jobs), "--release","-q", "--manifest-path", str(tree / "Cargo.toml"), "--target-dir", str(target)]
    for command in (["cargo", "build", *cargo], ["cargo", "test", "--no-run", *cargo]):
        code, output, _ = run(command, FIRST_LIMIT)
        if code == 0:
            continue
        if code == 101 and "could not compile" in output and not re.search(NO_JUDGE, output):
            return f"BREAKS (does not build): {output.strip()[-800:]}"
        ended = "past its time limit" if code is None else f"exit {code}"
        return f"NOT JUDGED (the build: {ended}): {' '.join(output.split())[-300:]}"
    return ""


def commands(tree: Path, name: str, args) -> dict[str, list[str]]:
    """Each check's command, in order; none runs more than --jobs at a time."""
    target, jobs = args.work / "target", str(args.jobs)
    binaries = target / "release"
    scenarios = sorted(str(p) for p in (ROOT / "conformance" / "scenarios").glob("*.json"))
    return {
        "SingleStepTests sample": [str(binaries / "sst"), str(args.vectors), "--limit", "100", "--jobs", jobs],
        "Dormann": [str(binaries / "dormann"),
                    str(args.dormann / "bin_files" / "6502_functional_test.bin"),
                    str(args.dormann / "6502_decimal_test.bin")],
        "lockstep scenarios": [sys.executable, str(ROOT / "scripts" / "lockstep.py"), *scenarios,
                               "--python", args.python, "--rust", str(binaries / "trace"),
                               "--jobs", jobs, "--traces", str(args.work / "traces" / name)],
        "cargo test": ["cargo", "test", "-j", jobs, "--release", "-q", "--manifest-path", str(tree / "Cargo.toml"),
                       "--target-dir", str(target), "--", "--test-threads", jobs],
    }  # fmt: skip


def judge(tree: Path, name: str, args, limits: dict[str, float], times: dict[str, float]) -> str:
    """"MISSED", "caught by ...", "BREAKS ..." or "NOT JUDGED ..."."""
    broken = build(tree, args.work / "target", args.jobs)
    if broken:
        return broken
    for check, command in commands(tree, name, args).items():
        limit = limits.get(check, FIRST_LIMIT)
        code, output, times[check] = run(command, limit)
        said = f"past {limit:.0f} s" if code is None else verdict(check, code, output, tree)
        if said == "fail":
            return f"caught by {check}"
        if said != "pass":
            return f"NOT JUDGED ({check}: {said})"
    return "MISSED"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--vectors", type=Path, required=True)
    parser.add_argument("--dormann", type=Path, required=True)
    parser.add_argument("--work", type=Path, default=ROOT / "external" / "faults")
    parser.add_argument("--python", default=str(ROOT / "external" / "6502-python" / ".venv" / "bin" / "python"),
                        help="the reference's interpreter, for lockstep.py")  # fmt: skip
    parser.add_argument("--only", choices=list(FAULTS))
    parser.add_argument("--jobs", type=int, default=int(os.environ.get("JOBS", "4")),
                        help="how many processes or threads one check may run (default: JOBS, or 4)")  # fmt: skip
    args = parser.parse_args()
    args.work = args.work.resolve()
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))  # so that run() ends what it started
    for path in (args.vectors, args.dormann / "bin_files" / "6502_functional_test.bin",
                 args.dormann / "6502_decimal_test.bin"):  # fmt: skip
        if not path.exists() or path.is_dir() and not any(path.iterdir()):
            print(f"NOT RUN: {path} is not there, or empty")
            return 2
    limits: dict[str, float] = {}
    times: dict[str, float] = {}
    first = (ROOT / "src" / "core.rs").read_text().splitlines()[0]
    for name, file, new in ((CONTROL, None, ""), (SELF_TEST, "core.rs", first + " (a comment)")):
        placed = plant(args.work / name, file, first, new)
        said = judge(args.work / name, name, args, limits, times) if placed else "BREAKS"
        print(f"{name}: {said}, as it must be" if said == "MISSED" else f"{name}: {said}", flush=True)
        if said != "MISSED":
            print("the unchanged source does not pass: nothing concluded")
            return 2
        limits = {check: max(LIMIT_FLOOR, LIMIT_FACTOR * took) for check, took in times.items()}
    counts = dict.fromkeys(("caught", "MISSED", "NOT JUDGED", "BREAKS"), 0)
    chosen = [args.only] if args.only else list(FAULTS)
    for name in chosen:
        if plant(args.work / name, *FAULTS[name]):
            said = judge(args.work / name, name, args, limits, times)
        else:
            said = f"BREAKS (its text is not in {FAULTS[name][0]} exactly once)"
        print(f"{name}: {said}", flush=True)
        counts[next(kind for kind in counts if said.startswith(kind))] += 1
    print(f"{counts['caught']} of {len(chosen)} caught, " + ", ".join(
        f"{n} {kind}" for kind, n in counts.items() if kind != "caught"))  # fmt: skip
    return 0 if counts["caught"] == len(chosen) else 1


if __name__ == "__main__":
    raise SystemExit(main())
