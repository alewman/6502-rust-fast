#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""ladder.sh and seeded_faults.py must not pass, or count a fault as caught, on a program
that crashed, was killed or did nothing. Stand-ins only: no network, no build. The rung
scripts have test_scripts.py. ``python3 scripts/test_gate.py``"""

import os
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

import seeded_faults

SCRIPTS = Path(__file__).resolve().parent
TREE = Path("/work/some-fault")
SST = "6502: {0} / 25600 cases\nnes6502: {0} / 25600 cases\n"
DORMANN = "functional: trap at $3469 after 9 instructions ({})\ndecimal: trap at $044B after 9 instructions, ERROR = 0 (success)\n"
REFLOCK = "{} of 2108 cases identical; 9 boundaries\n"
TESTS = "thread 't' panicked at tests/digests.rs:9:9:\n{}\n\ntest result: FAILED. 3 passed; 1 failed; 0 ignored\n"
CORE = "thread '<unnamed>' (9) panicked at {}:20:5:\nattempt to add with overflow\n"


class Verdicts(unittest.TestCase):
    def check(self, check, code, output, expected):
        said = seeded_faults.verdict(check, code, output, TREE)
        said = said if said in ("pass", "fail") else "not judged"
        self.assertEqual(said, expected, (check, code, output))

    def test_a_whole_pass(self):
        self.check("reflock", 0, REFLOCK.format(2108), "pass")
        self.check("sst", 0, SST.format("25600 passed, 0 failed"), "pass")
        self.check("dormann", 0, DORMANN.format("success"), "pass")
        self.check("rung4", 0, "11 of 11 scenarios identical\n", "pass")
        self.check("tests", 0, "test result: ok. 4 passed; 0 failed; 0 ignored\n", "pass")

    def test_an_exit_of_0_without_the_whole_count_is_not_a_pass(self):
        for check in seeded_faults.PASSED:
            self.check(check, 0, "", "not judged")
        self.check("reflock", 0, "0 of 0 cases identical; 0 boundaries\n", "not judged")
        self.check("sst", 0, SST.format("0 passed, 0 failed").replace("25600 ", "0 "), "not judged")
        self.check("rung4", 0, "0 of 0 scenarios identical\n", "not judged")

    def test_a_check_that_says_no(self):
        self.check("reflock", 1, REFLOCK.format(2107), "fail")
        sst = SST.format("25599 passed, 1 failed").replace("\nnes", "\n  1d 5a 06: cycles is 5, expected 4\nnes")
        self.check("sst", 1, "  1d 5a 06: cycles is 5, expected 4\n" + sst, "fail")
        self.check("dormann", 1, DORMANN.format("FAILED: see the test's listing"), "fail")
        self.check("dormann", 101, "panicked at src/bin/dormann.rs:9:9:\nno trap within 40000000 instructions", "fail")
        self.check("rung4", 1, 'jam: {\n "index": 3\n}\n10 of 11 scenarios identical\n', "fail")
        self.check("tests", 101, TESTS.format("6502: opcodes that differ"), "fail")

    def test_tests_left_out_judge_nothing(self):
        done, none = "test result: ok. {} passed; 0 failed; {} ignored\n", "test result: ok. 0 passed; 0 failed; 0 ignored\n"
        self.check("tests", 0, none + done.format(4, 0) + none, "pass")
        self.check("tests", 0, none, "not judged")
        self.check("tests", 0, done.format(0, 4) + done.format(11, 0), "not judged")
        self.check("tests", 0, done.format(11, 0) + done.format(3, 1), "not judged")

    def test_a_panic_in_the_core_is_the_faults(self):
        self.check("sst", 101, CORE.format("src/alu.rs"), "fail")
        self.check("reflock", 101, CORE.format(f"{TREE}/src/frame.rs"), "fail")
        self.check("reflock", 101, CORE.format("src/main.rs"), "not judged")
        self.check("sst", 101, CORE.format("src/bin/sst.rs"), "not judged")
        self.check("sst", 101, CORE.format("/registry/serde_json/src/state.rs"), "not judged")

    def test_a_check_that_did_not_end_judges_nothing(self):
        for check in seeded_faults.PASSED:
            for code in (1, 2, 101, 137, -9):
                self.check(check, code, "", "not judged")
        self.check("rung4", 1, "jam: rust failed (exit -9): \n10 of 11 scenarios identical\n", "not judged")
        self.check("rung4", 1, "jam: rust wrote 3 boundaries of 40\n10 of 11 scenarios identical\n", "not judged")
        self.check("tests", 101, TESTS.format("jam: the trace program failed"), "not judged")
        self.check("tests", 101, "error: could not compile\n", "not judged")
        self.check("tests", 101, TESTS.format("No space left on device"), "not judged")
        self.check("reflock", 1, "No space left on device\n" + REFLOCK.format(3), "not judged")


class Runner(unittest.TestCase):
    def test_a_time_limit_leaves_no_process(self):
        with tempfile.TemporaryDirectory() as folder:
            mark = Path(folder) / "alive"
            code, _, _ = seeded_faults.run(["bash", "-c", f"(sleep 1.5; touch {mark}) & wait"], 0.5)
            time.sleep(1.5)
            self.assertIsNone(code)
            self.assertFalse(mark.exists())

    def start(self, *arguments, **environment):
        return subprocess.run(
            [sys.executable, str(SCRIPTS / "seeded_faults.py"), *arguments],
            capture_output=True, text=True, env={**os.environ, **environment}, check=False,
        )  # fmt: skip

    def test_an_unknown_or_empty_selection_is_refused(self):
        for name in ("", "no-such-fault"):
            self.assertEqual(self.start("--only", name).returncode, 2)

    def test_missing_input_is_not_run(self):
        with tempfile.TemporaryDirectory() as empty:
            ended = self.start(VECTORS=empty, DORMANN=empty, REFERENCE=empty)
        self.assertEqual(ended.returncode, 2)
        self.assertIn("NOT RUN", ended.stdout)


class Ladder(unittest.TestCase):
    """The whole of ladder.sh with SKIP_PYTHON=1, on stand-ins that pass."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        shutil.copytree(SCRIPTS, self.root / "scripts")
        for name in ("test_scripts.py", "test_gate.py"):  # (or this would run itself)
            (self.root / "scripts" / name).write_text("")
        for name in ("bin_files/6502_functional_test.bin", "6502_decimal_test.bin"):
            (self.root / "dormann" / name).parent.mkdir(parents=True, exist_ok=True)
            (self.root / "dormann" / name).write_text("")
        self.program("bin/rustup", f"echo {self.root}/none")
        self.program("bin/cargo", "exit 0")
        self.program("bin/rustc", "echo rustc")
        self.program("target/release/dormann", "exit 0")
        self.program("target/release/sst", "; ".join(
            f"echo '{name}: 2560000 passed, 0 failed / 2560000 cases'" for name in ("6502", "nes6502")))  # fmt: skip
        self.reflock("echo '2108 of 2108 cases identical; 9 boundaries'")

    def program(self, name, body):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(f"#!/bin/bash\n{body}\n")
        path.chmod(0o755)

    def reflock(self, body):
        self.program("tools/reflock/target/release/reflock", body)

    def ladder(self, **environment):
        ended = subprocess.run(
            [str(self.root / "scripts" / "ladder.sh")], capture_output=True, text=True, check=False,
            env={**os.environ, "PATH": f"{self.root}/bin:{os.environ['PATH']}", "SKIP_PYTHON": "1",
                 "REFERENCE": f"{self.root}/none", "DORMANN": f"{self.root}/dormann", **environment},
        )  # fmt: skip
        return ended.returncode, ended.stdout.splitlines()[-1]

    def test_without_python_the_last_line_says_what_was_not_run(self):
        status, last = self.ladder()
        self.assertEqual(status, 0, last)
        self.assertIn("NOT RUN", last)
        self.assertNotIn("GREEN", last)

    def test_a_reference_off_its_pin_is_red(self):
        status, last = self.ladder(SKIP_PYTHON="0")
        self.assertEqual(status, 2)
        self.assertIn("LADDER RED: the reference is at its pin", last)

    def test_a_reflock_that_did_nothing_is_red(self):
        log = self.root / "external" / "ladder-reflock.log"  # where an earlier ladder kept it
        log.parent.mkdir()
        log.write_text("2108 of 2108 cases identical; 9 boundaries\n")
        for body in ("exit 0", "echo '0 of 0 cases identical; 0 boundaries'", "kill -9 $$", "exit 1"):
            self.reflock(body)
            status, last = self.ladder()
            self.assertNotEqual(status, 0, body)
            self.assertIn("LADDER RED: lockstep against 6502-rust", last)


if __name__ == "__main__":
    unittest.main()
