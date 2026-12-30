#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The rung scripts must fail when a program they run crashes, writes nothing or is handed
nothing. Run on a copy of scripts/ with stand-ins for cargo, the reference and this crate's
programs: no network, no build. ``python3 scripts/test_scripts.py``"""

import json
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent

# Stands for the reference's interpreter: writes a trace of two boundaries, or compares.
PYTHON = """case $1 in
*reference_trace.py) printf 'a\\nb\\n' > "$4" ;;
*) if cmp -s "$2" "$3"; then echo "traces are identical"; else echo differs; exit 1; fi ;;
esac"""


class Scripts(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        shutil.copytree(SCRIPTS, self.root / "scripts")
        self.python = self.program("python", PYTHON)
        self.program("bin/cargo", "exit 0")
        self.scenario = self.root / "s.json"
        self.scenario.write_text(json.dumps({"steps": 2}))

    def program(self, name, body):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(f"#!/bin/bash\n{body}\n")
        path.chmod(0o755)
        return path

    def run_script(self, *command, **environment):
        path = f"{self.root / 'bin'}:{os.environ['PATH']}"
        result = subprocess.run(
            [str(word) for word in command], capture_output=True, text=True,
            env={**os.environ, "PATH": path, **environment},
        )  # fmt: skip
        return result.returncode, result.stdout + result.stderr

    def lockstep(self, trace, python=None):
        self.program("target/release/trace", trace)
        script = self.root / "scripts" / "lockstep.py"
        return self.run_script("python3", script, self.scenario, "--python", python or self.python)

    def test_lockstep_passes_equal_traces(self):
        status, text = self.lockstep("""printf 'a\\nb\\n' > "$3" """)
        self.assertEqual(status, 0, text)
        self.assertIn("1 of 1 scenarios identical", text)

    def test_lockstep_fails_a_different_trace(self):
        self.assertEqual(self.lockstep("""printf 'a\\nc\\n' > "$3" """)[0], 1)

    def test_lockstep_does_not_judge_an_earlier_runs_trace(self):
        traces = self.root / "external" / "traces"
        traces.mkdir(parents=True)
        (traces / "s.rust.jsonl").write_text("a\nb\n")
        status, text = self.lockstep("exit 0")
        self.assertEqual(status, 1, text)
        self.assertIn("rust wrote 0 boundaries of 2", text)

    def test_lockstep_fails_when_neither_wrote_a_boundary(self):
        self.python = self.program("python", PYTHON.replace("printf 'a\\nb\\n'", "printf ''"))
        self.assertEqual(self.lockstep(': > "$3"')[0], 1)

    def test_lockstep_says_how_a_program_ended(self):
        status, text = self.lockstep("kill -9 $$")
        self.assertEqual(status, 1)
        self.assertIn("rust failed (exit -9)", text)

    def test_lockstep_without_the_reference_names_the_fetch_script(self):
        status, text = self.lockstep("exit 0", python=self.root / "none")
        self.assertEqual(status, 2)
        self.assertIn("fetch_6502python.sh", text)

    def rung2(self, passed, status=0, **environment):
        lines = "; ".join(
            f"echo '{name}: {passed} passed, 0 failed / {passed} cases'"
            for name in ("6502", "nes6502")
        )
        self.program("target/release/sst", f"{lines}; exit {status}")
        return self.run_script(self.root / "scripts" / "rung2.sh", self.root, **environment)[0]

    def test_rung2_passes_only_a_whole_corpus(self):
        self.assertEqual(self.rung2(2560000), 0)
        self.assertEqual(self.rung2(2560000, LIMIT="20000"), 0)
        self.assertEqual(self.rung2(25600, LIMIT="100"), 0)
        self.assertEqual(self.rung2(2559999), 1)
        self.assertEqual(self.rung2(0), 1)
        self.assertEqual(self.rung2(0, LIMIT="0"), 1)
        self.assertEqual(self.rung2(2560000, status=101), 101)

    def test_rungs_1_and_3_name_the_missing_program(self):
        for rung in ("rung1.sh", "rung3.sh"):
            status, text = self.run_script(self.root / "scripts" / rung, self.root)
            self.assertEqual(status, 2, text)
            self.assertIn("fetch_dormann_tests.py", text)


if __name__ == "__main__":
    unittest.main()
