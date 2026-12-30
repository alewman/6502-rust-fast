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
its end and said no has caught a fault: a time limit, a kill or missing input
is NOT JUDGED, and a fault that does not build BREAKS. Neither counts as caught.

    seeded_faults.py --vectors DIR --dormann DIR [--python REFERENCE_PYTHON] [--work DIR] [--only NAME]
"""

from __future__ import annotations

import argparse
import os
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
}


CONTROL = "control"
SELF_TEST = "comment-only"  # a fault that is none: the gate must miss it
LIMIT_FACTOR, LIMIT_FLOOR = 10, 60.0  # a check's time limit: times its time on the unchanged copy


def run(command: list[str], limit: float) -> tuple[str, float]:
    """"pass", "fail" (it ran to its end and says no) or why it judged nothing; and its seconds."""
    began = time.monotonic()
    process = subprocess.Popen(
        ["nice", *command], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
        start_new_session=True,
    )
    try:
        output, _ = process.communicate(timeout=limit)
    except subprocess.TimeoutExpired:
        os.killpg(process.pid, signal.SIGKILL)
        process.communicate()
        return f"past {limit:.0f} s", limit
    took = time.monotonic() - began
    if process.returncode == 0:
        return "pass", took
    # 1: the program's own verdict; 101: a Rust panic (a failed test, or the faulty core itself)
    killed = "signal: " in output or "exit -" in output
    if process.returncode in (1, 101) and not killed:
        return "fail", took
    return f"exit {process.returncode}: {output.strip()[-300:]}", took


def plant(tree: Path, file: str | None, old: str, new: str) -> None:
    if tree.exists():
        shutil.rmtree(tree)
    for folder in ("src", "tests", "conformance"):
        shutil.copytree(ROOT / folder, tree / folder, copy_function=shutil.copyfile)
    for name in ("Cargo.toml", "Cargo.lock"):
        shutil.copyfile(ROOT / name, tree / name)  # (new file times: cargo goes by them)
    if file:
        source = tree / "src" / file
        text = source.read_text()
        if text.count(old) != 1:
            raise SystemExit(f"the fault's text is not in {file} exactly once: {old!r}")
        source.write_text(text.replace(old, new))


def judge(tree: Path, name: str, args, limits: dict[str, float], times: dict[str, float]) -> str:
    """"MISSED", "caught by ...", "BREAKS ..." or "NOT JUDGED ..."."""
    target = args.work / "target"
    cargo = ["--release", "-q", "--manifest-path", str(tree / "Cargo.toml"), "--target-dir", str(target)]
    for command in (["cargo", "build", *cargo], ["cargo", "test", "--no-run", *cargo]):
        build = subprocess.run(["nice", *command], capture_output=True, text=True)
        if build.returncode:
            return f"BREAKS (does not build): {build.stderr.strip()[-800:]}"
    binaries = target / "release"
    scenarios = sorted(str(p) for p in (ROOT / "conformance" / "scenarios").glob("*.json"))
    checks = {
        "SingleStepTests sample": [str(binaries / "sst"), str(args.vectors), "--limit", "100"],
        "Dormann": [str(binaries / "dormann"),
                    str(args.dormann / "bin_files" / "6502_functional_test.bin"),
                    str(args.dormann / "6502_decimal_test.bin")],
        "lockstep scenarios": [sys.executable, str(ROOT / "scripts" / "lockstep.py"), *scenarios,
                               "--python", args.python, "--rust", str(binaries / "trace"), "--traces", str(args.work / "traces" / name)],
        "cargo test": ["cargo", "test", *cargo],
    }  # fmt: skip
    for check, command in checks.items():
        verdict, times[check] = run(command, limits.get(check, 3600.0))
        if verdict == "fail":
            return f"caught by {check}"
        if verdict != "pass":
            return f"NOT JUDGED ({check}: {verdict})"
    return "MISSED"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--vectors", type=Path, required=True)
    parser.add_argument("--dormann", type=Path, required=True)
    parser.add_argument("--work", type=Path, default=ROOT / "external" / "faults")
    parser.add_argument("--python", default=str(ROOT / "external" / "6502-python" / ".venv" / "bin" / "python"),
                        help="the reference's interpreter, for lockstep.py")  # fmt: skip
    parser.add_argument("--only", choices=list(FAULTS))
    args = parser.parse_args()
    for path in (args.vectors, args.dormann / "bin_files" / "6502_functional_test.bin",
                 args.dormann / "6502_decimal_test.bin"):  # fmt: skip
        if not path.exists() or path.is_dir() and not any(path.iterdir()):
            print(f"NOT RUN: {path} is not there, or empty")
            return 2
    limits: dict[str, float] = {}
    times: dict[str, float] = {}
    first = (ROOT / "src" / "core.rs").read_text().splitlines()[0]
    for name, file, new in ((CONTROL, None, ""), (SELF_TEST, "core.rs", first + " (a comment)")):
        plant(args.work / name, file, first, new)
        verdict = judge(args.work / name, name, args, limits, times)
        print(f"{name}: {verdict}, as it must be" if verdict == "MISSED" else f"{name}: {verdict}", flush=True)
        if verdict != "MISSED":
            print("the unchanged source does not pass: nothing concluded")
            return 2
        limits = {check: max(LIMIT_FLOOR, LIMIT_FACTOR * took) for check, took in times.items()}
    counts: dict[str, int] = {}
    chosen = [args.only] if args.only else list(FAULTS)
    for name in chosen:
        plant(args.work / name, *FAULTS[name])
        verdict = judge(args.work / name, name, args, limits, times)
        print(f"{name}: {verdict}", flush=True)
        kind = "caught" if verdict.startswith("caught") else " ".join(verdict.split(" (")[0].split())
        counts[kind] = counts.get(kind, 0) + 1
    others = "".join(f", {counts.get(kind, 0)} {kind}" for kind in ("MISSED", "NOT JUDGED", "BREAKS"))
    print(f"{counts.get('caught', 0)} of {len(chosen)} caught{others}")
    return 0 if counts.get("caught", 0) == len(chosen) else 1


if __name__ == "__main__":
    raise SystemExit(main())
