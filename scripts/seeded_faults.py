#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""A gate that cannot fail proves nothing: build the fork with one fault at a
time and run the gate's checks against it; every fault must be caught.

Each fault is one exact text replacement in a fresh copy of the crate
(``src/``, ``bench/``, ``tools/reflock``, ``Cargo.toml``), written with new
timestamps so cargo cannot reuse a stale build (methodology, "Gates"). Each
check runs (not only until the first catches), so the table says which
checks see which fault:

- ``reflock``: the lockstep against 6502-rust (tools/reflock, full);
- ``sst``: SingleStepTests, 100 cases an opcode, both sets;
- ``dormann``: rung 3;
- ``rung4``: the interrupt scenarios in lockstep with 6502-python
  (``--no-python`` leaves it out);
- ``tests``: the crate's own tests (`cargo test`).

    seeded_faults.py [--only NAME] [--no-python] [--jobs N]

Faults 1-10 are 6502-rust's own (its scripts/seeded_faults.py), carried to
this tree's text; the rest are in the functions this fork changed.
"""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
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
}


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


def run(command: list[str], **kw) -> bool:
    return subprocess.run(["nice", *command], capture_output=True, text=True, **kw).returncode == 0


def first(*paths: Path) -> Path:
    for p in paths:
        if p.exists():
            return p
    return paths[0]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--only")
    parser.add_argument("--no-python", action="store_true")
    parser.add_argument("--jobs", type=int, default=int(os.environ.get("JOBS", "4")))
    parser.add_argument("--work", type=Path, default=ROOT / "external" / "faults")
    args = parser.parse_args()
    reference = Path(os.environ.get("REFERENCE") or first(ROOT / "external" / "6502-python",
                                                          UP / "6502-rust" / "external" / "6502-python"))
    vectors = Path(os.environ.get("VECTORS") or first(reference / "tests" / "6502_test_vectors",
                                                      UP / "6502-python" / "tests" / "6502_test_vectors"))
    dormann = Path(os.environ.get("DORMANN") or first(reference / "tests" / "dormann",
                                                      UP / "6502-python" / "tests" / "dormann"))
    python = reference / ".venv" / "bin" / "python"
    scenarios = sorted(str(p) for p in (ROOT / "conformance" / "scenarios").glob("*.json"))
    names = [n for n in FAULTS if not args.only or n == args.only]
    missed = 0
    target = args.work / "target"
    for name in names:
        file, old, new = FAULTS[name]
        tree = args.work / name
        if tree.exists():
            # Moved aside, not deleted: the previous run's copy.
            aside = args.work / "old" / f"{name}-{os.getpid()}"
            aside.parent.mkdir(parents=True, exist_ok=True)
            tree.rename(aside)
        for part in ("src", "bench", "tools", "conformance", "tests"):
            fresh_copy(ROOT / part, tree / part)
        for f in ("Cargo.toml", "Cargo.lock"):
            shutil.copy(ROOT / f, tree / f)
        source = tree / "src" / file
        text = source.read_text()
        if text.count(old) != 1:
            print(f"{name}: the fault's text is not in {file} exactly once")
            return 2
        source.write_text(text.replace(old, new))
        env = dict(os.environ, CARGO_TARGET_DIR=str(target))
        for manifest in (tree / "Cargo.toml", tree / "tools" / "reflock" / "Cargo.toml"):
            build = subprocess.run(["nice", "cargo", "build", "-j", str(args.jobs), "--release", "-q",
                                    "--manifest-path", str(manifest)], capture_output=True, text=True, env=env)
            if build.returncode:
                print(f"{name}: does not build\n{build.stderr[-800:]}")
                return 2
        binaries = target / "release"
        caught = []
        if not run([str(binaries / "reflock"), "--jobs", str(args.jobs), "--dormann", str(dormann)]):
            caught.append("reflock")
        if not run([str(binaries / "sst"), str(vectors), "--limit", "100", "--jobs", str(args.jobs)]):
            caught.append("sst")
        if not run([str(binaries / "dormann"), str(dormann / "bin_files" / "6502_functional_test.bin"),
                    str(dormann / "6502_decimal_test.bin")]):
            caught.append("dormann")
        if not args.no_python and not run([sys.executable, str(ROOT / "scripts" / "lockstep.py"), *scenarios,
                                           "--rust", str(binaries / "trace"), "--python", str(python),
                                           "--jobs", str(args.jobs), "--traces", str(args.work / "traces" / name)]):
            caught.append("rung4")
        tests = subprocess.run(["nice", "cargo", "test", "-j", str(args.jobs), "--release", "-q",
                                "--manifest-path", str(tree / "Cargo.toml")],
                               capture_output=True, text=True, env=env)
        if tests.returncode != 0:
            caught.append("tests")
        print(f"{name}: {'caught by ' + ', '.join(caught) if caught else 'MISSED'}", flush=True)
        missed += not caught
    print(f"{len(names) - missed} caught, {missed} missed (of {len(names)})")
    return 1 if missed else 0


if __name__ == "__main__":
    raise SystemExit(main())
