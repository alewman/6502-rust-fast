#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""A gate that cannot fail proves nothing: build the fork with one fault at a
time and run the gate's checks against it; every fault must be caught.

Each fault is one exact text replacement in a fresh copy of the crate
(``src/``, ``bench/``, ``tools/reflock``, ``Cargo.toml``), written with new
timestamps so cargo cannot reuse a stale build (methodology, "Gates"). Every
check runs (not only until the first catches), so the table says which
checks see which fault:

- ``reflock``: the lockstep against 6502-rust (tools/reflock, full);
- ``sst``: SingleStepTests, 100 cases an opcode, both sets;
- ``dormann``: rung 3;
- ``rung4``: the interrupt scenarios in lockstep with 6502-python
  (``--no-python`` leaves it out);
- ``tests``: the crate's own tests (`cargo test`).

The unchanged source goes first and must pass every check; then a changed
comment, which must be MISSED; otherwise nothing is concluded. Only a check
that ran to its end and said no, or a panic in the core itself, has caught a
fault. A time limit, a kill, missing input, a full disk or tests left out are NOT JUDGED; a
fault that does not build, or whose text is not in its file exactly once,
BREAKS. Any fault MISSED, NOT JUDGED or BREAKS makes the exit non-zero.

    seeded_faults.py [--only NAME] [--no-python] [--jobs N]

REFERENCE, VECTORS and DORMANN say where the inputs are, as for ladder.sh.
Faults 1-10 are 6502-rust's own (its scripts/seeded_faults.py), carried to
this tree's text; the rest are in the functions this fork changed, three
for halted_address, one for a restored skipped_poll, and three (2026-12-31)
for the reference's interrupt-polling, interrupt and DMA-stall tests.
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
UP = ROOT.parent

# name: (file under src/, exact text, replacement)
FAULTS: dict[str, tuple[str, str, str]] = {
    # -- 6502-rust's ten ------------------------------------------------------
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
    # -- in the functions the fork changed (the cold sequences, execute) -------
    "halted-no-read": (
        "cpu.rs",
        "        self.read(0xFFFF);\n        1",
        "        1",
    ),
    "extra-kept": (
        "cpu.rs",
        "            self.extra = 0;\n            return cycles + extra;",
        "            return cycles + extra;",
    ),
    "irq-entry-b-set": (
        "control.rs",
        "        self.interrupt(vector, (self.p | U) & !B);",
        "        self.interrupt(vector, self.p | U | B);",
    ),
    # A hand-made state's skipped_poll (6502-python's 8f97d97): only a restored state shows it.
    "skipped-poll-ignored": (
        "frame.rs",
        "                if polled & NO_POLL != 0 {\n",
        "                if false {\n",
    ),
    # halted_address (6502-python's a55e10f): caught by the tests check.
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
    # The reference's interrupt-polling, interrupt and DMA-stall tests (2026-12-31), one fault
    # per group, carried to this tree's text as in 6502-rust.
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
SELF_TEST = "comment-only"  # a fault that is none: every check must pass it
LIMIT_FACTOR, LIMIT_FLOOR = 10, 60.0  # a check's time limit: times its time on the unchanged copy
FIRST_LIMIT = 3600.0  # for a build, and for each check on the unchanged copy

# What a check prints when it ran to its end: all of it passed (exit 0), or it says no.
PASSED = {
    "reflock": r"^2108 of 2108 cases identical; .*",
    "sst": r"^6502: 25600 passed, 0 failed / 25600 cases\nnes6502: 25600 passed, 0 failed / 25600 cases$",
    "dormann": r"^functional: .*\(success\)\ndecimal: .* ERROR = 0 \(success\)$",
    "rung4": r"^11 of 11 scenarios identical$",
    # Some test ran, and none was left out.
    "tests": r"\A(?!(?s:.*) [1-9]\d* ignored)(?s:.*)^test result: ok\. [1-9]\d* passed; 0 failed",
}
SAID_NO = {
    "reflock": (1, r"^\d+ of 2108 cases identical; |a valid state: "),
    "sst": (1, r"^6502: \d+ passed, \d+ failed / 25600 cases\n(?s:.*)^nes6502: \d+ passed, \d+ failed / 25600 cases$"),
    "dormann": (1, r"^functional: .*\ndecimal: .*ERROR = |no trap within "),
    "rung4": (1, r"^\S+: \{$"),  # a divergence, not "failed" or "wrote N boundaries"
    # A test's own assertion, but not the one that says a program did not end well.
    "tests": (101, r"panicked at .*\n(?!.*the trace program failed)(?s:.*)^test result: FAILED"),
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


def run(command: list[str], limit: float, env: dict[str, str] | None = None) -> tuple[int | None, str, float]:
    """The exit code (None: past its time limit), the output, the seconds. In a process
    group of its own, and nothing of it is left when this returns."""
    began = time.monotonic()
    code, output = None, ""
    with subprocess.Popen(["nice", *command], stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                          text=True, errors="replace", env=env, start_new_session=True) as process:  # fmt: skip
        try:
            output, _ = process.communicate(timeout=limit)
            code = process.returncode
        except subprocess.TimeoutExpired:
            pass
        finally:
            with contextlib.suppress(ProcessLookupError):
                os.killpg(process.pid, signal.SIGKILL)
    return code, output, time.monotonic() - began


def fresh_copy(source: Path, dest: Path) -> None:
    """Copy a tree with new timestamps (shutil.copy, not copy2)."""
    for path in sorted(source.rglob("*")):
        if "target" in path.relative_to(source).parts:
            continue
        out = dest / path.relative_to(source)
        if path.is_dir():
            out.mkdir(parents=True, exist_ok=True)
        else:
            out.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(path, out)


def plant(tree: Path, file: str | None, old: str, new: str) -> bool:
    """A fresh copy of the crate with the fault in it; False if its text is not there once."""
    if tree.exists():  # Moved aside, not deleted: the previous run's copy.
        aside = tree.parent / "old" / f"{tree.name}-{time.time_ns()}"
        aside.parent.mkdir(parents=True, exist_ok=True)
        tree.rename(aside)
    for part in ("src", "bench", "tools", "conformance", "tests"):
        fresh_copy(ROOT / part, tree / part)
    for f in ("Cargo.toml", "Cargo.lock"):
        shutil.copy(ROOT / f, tree / f)
    if file is None:
        return True
    source = tree / "src" / file
    text = source.read_text()
    if text.count(old) != 1:
        return False
    source.write_text(text.replace(old, new))
    return True


def build(tree: Path, target: Path, jobs: int, env: dict[str, str]) -> str:
    """"" when everything built, or the verdict."""
    for name in ("reflock", "sst", "dormann", "trace"):  # never judge an earlier build
        (target / "release" / name).unlink(missing_ok=True)
    options = ["-j", str(jobs), "--release", "-q", "--manifest-path"]
    for command in (["cargo", "build", *options, str(tree / "Cargo.toml")],
                    ["cargo", "build", *options, str(tree / "tools" / "reflock" / "Cargo.toml")],
                    ["cargo", "test", "--no-run", *options, str(tree / "Cargo.toml")]):  # fmt: skip
        code, output, _ = run(command, FIRST_LIMIT, env)
        if code == 0:
            continue
        if code == 101 and "could not compile" in output and not re.search(NO_JUDGE, output):
            return f"BREAKS (does not build): {output.strip()[-800:]}"
        return f"NOT JUDGED (the build: {'past its time limit' if code is None else f'exit {code}'}): {' '.join(output.split())[-300:]}"
    return ""


def judge(tree: Path, args, inputs, limits: dict[str, float], times: dict[str, float]) -> str:
    """"MISSED", "caught by ...", "BREAKS ..." or "NOT JUDGED ..."."""
    vectors, dormann, python = inputs
    target = args.work / "target"
    env = dict(os.environ, CARGO_TARGET_DIR=str(target))
    broken = build(tree, target, args.jobs, env)
    if broken:
        return broken
    binaries, jobs = target / "release", str(args.jobs)
    scenarios = sorted(str(p) for p in (ROOT / "conformance" / "scenarios").glob("*.json"))
    checks = {
        "reflock": [str(binaries / "reflock"), "--jobs", jobs, "--dormann", str(dormann)],
        "sst": [str(binaries / "sst"), str(vectors), "--limit", "100", "--jobs", jobs],
        "dormann": [str(binaries / "dormann"), str(dormann / "bin_files" / "6502_functional_test.bin"),
                    str(dormann / "6502_decimal_test.bin")],
        "rung4": [sys.executable, str(ROOT / "scripts" / "lockstep.py"), *scenarios,
                  "--rust", str(binaries / "trace"), "--python", str(python),
                  "--jobs", jobs, "--traces", str(args.work / "traces" / tree.name)],
        "tests": ["cargo", "test", "-j", jobs, "--release", "-q", "--manifest-path", str(tree / "Cargo.toml"),
                  "--", "--test-threads", jobs],
    }  # fmt: skip
    if args.no_python:
        del checks["rung4"]
    caught, unjudged = [], []
    for check, command in checks.items():
        limit = limits.get(check, FIRST_LIMIT)
        code, output, times[check] = run(command, limit, env)
        said = f"past {limit:.0f} s" if code is None else verdict(check, code, output, tree)
        if said == "fail":
            caught.append(check)
        elif said != "pass":
            unjudged.append(f"{check}: {said}")
    by = f"caught by {', '.join(caught)}" if caught else ""
    if unjudged:
        return f"NOT JUDGED ({'; '.join(unjudged)})" + (f"; {by}" if by else "")
    return by or "MISSED"


def first(*paths: Path) -> Path:
    for p in paths:
        if p.exists():
            return p
    return paths[0]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--only", choices=list(FAULTS))
    parser.add_argument("--no-python", action="store_true")
    parser.add_argument("--jobs", type=int, default=int(os.environ.get("JOBS", "4")))
    parser.add_argument("--work", type=Path, default=ROOT / "external" / "faults")
    args = parser.parse_args()
    args.work = args.work.resolve()
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))  # so that run() ends what it started
    reference = Path(os.environ.get("REFERENCE") or first(ROOT / "external" / "6502-python",
                                                          UP / "6502-rust" / "external" / "6502-python"))  # fmt: skip
    vectors = Path(os.environ.get("VECTORS") or first(reference / "tests" / "6502_test_vectors",
                                                      UP / "6502-python" / "tests" / "6502_test_vectors"))  # fmt: skip
    dormann = Path(os.environ.get("DORMANN") or first(reference / "tests" / "dormann",
                                                      UP / "6502-python" / "tests" / "dormann"))  # fmt: skip
    python = reference / ".venv" / "bin" / "python"
    needed = [vectors / "6502" / "v1", vectors / "nes6502" / "v1",
              dormann / "bin_files" / "6502_functional_test.bin", dormann / "6502_decimal_test.bin"]  # fmt: skip
    for path in needed + ([] if args.no_python else [python]):
        if not path.exists() or (path.is_dir() and not any(path.iterdir())):
            print(f"NOT RUN: {path} is not there, or empty")
            return 2
    limits: dict[str, float] = {}
    times: dict[str, float] = {}
    line = (ROOT / "src" / "core.rs").read_text().splitlines()[0]
    for name, file, new in ((CONTROL, None, ""), (SELF_TEST, "core.rs", line + " (a comment)")):
        placed = plant(args.work / name, file, line, new)
        said = judge(args.work / name, args, (vectors, dormann, python), limits, times) if placed else "BREAKS"
        print(f"{name}: {said}" + (f", as it must be ({', '.join(times)})" if said == "MISSED" else ""), flush=True)
        if said != "MISSED":
            print("the unchanged source does not pass every check: nothing concluded")
            return 2
        limits = {check: max(LIMIT_FLOOR, LIMIT_FACTOR * took) for check, took in times.items()}
    counts = dict.fromkeys(("caught", "MISSED", "NOT JUDGED", "BREAKS"), 0)
    chosen = [args.only] if args.only else list(FAULTS)
    for name in chosen:
        if plant(args.work / name, *FAULTS[name]):
            said = judge(args.work / name, args, (vectors, dormann, python), limits, times)
        else:
            said = f"BREAKS (its text is not in {FAULTS[name][0]} exactly once)"
        print(f"{name}: {said}", flush=True)
        counts[next(kind for kind in counts if said.startswith(kind))] += 1
    print(", ".join(f"{n} {kind}" for kind, n in counts.items()) + f" (of {len(chosen)})"
          + ("; rung4 NOT RUN (--no-python)" if args.no_python else ""))  # fmt: skip
    return 0 if counts["caught"] == len(chosen) else 1


if __name__ == "__main__":
    raise SystemExit(main())
