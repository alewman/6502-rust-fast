#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""seeded_faults.py must not pass, or count a fault as caught, on a program that crashed, was
killed or did nothing. Stand-ins only: no network, no build. The rung
scripts have test_scripts.py. ``python3 scripts/test_gate.py``"""

import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

import seeded_faults

SCRIPTS = Path(__file__).resolve().parent
TREE = Path("/work/some-fault")
SST = "6502: {0} / 25600 cases\nnes6502: {0} / 25600 cases\n"
DORMANN = "functional: trap at $3469 after 9 instructions ({})\ndecimal: trap at $044B after 9 instructions, ERROR = 0 (success)\n"
TESTS = "thread 't' panicked at tests/digests.rs:9:9:\n{}\n\ntest result: FAILED. 3 passed; 1 failed; 0 ignored\n"
CORE = "thread '<unnamed>' (9) panicked at {}:20:5:\nattempt to add with overflow\n"


class Verdicts(unittest.TestCase):
    def check(self, check, code, output, expected):
        said = seeded_faults.verdict(check, code, output, TREE)
        said = said if said in ("pass", "fail") else "not judged"
        self.assertEqual(said, expected, (check, code, output))

    def test_a_whole_pass(self):
        self.check("SingleStepTests sample", 0, SST.format("25600 passed, 0 failed"), "pass")
        self.check("Dormann", 0, DORMANN.format("success"), "pass")
        self.check("lockstep scenarios", 0, "11 of 11 scenarios identical\n", "pass")
        self.check("cargo test", 0, "test result: ok. 4 passed; 0 failed; 0 ignored\n", "pass")

    def test_an_exit_of_0_without_the_whole_count_is_not_a_pass(self):
        for check in seeded_faults.PASSED:
            self.check(check, 0, "", "not judged")
        self.check("SingleStepTests sample", 0, SST.format("0 passed, 0 failed").replace("25600 ", "0 "), "not judged")
        self.check("lockstep scenarios", 0, "0 of 0 scenarios identical\n", "not judged")

    def test_a_check_that_says_no(self):
        sst = SST.format("25599 passed, 1 failed").replace("\nnes", "\n  1d 5a 06: cycles is 5, expected 4\nnes")
        self.check("SingleStepTests sample", 1, "  1d 5a 06: cycles is 5, expected 4\n" + sst, "fail")
        self.check("Dormann", 1, DORMANN.format("FAILED: see the test's listing"), "fail")
        self.check("Dormann", 101, "panicked at src/bin/dormann.rs:9:9:\nno trap within 40000000 instructions", "fail")
        self.check("lockstep scenarios", 1, 'jam: {\n "index": 3\n}\n10 of 11 scenarios identical\n', "fail")
        self.check("cargo test", 101, TESTS.format("6502: opcodes that differ"), "fail")

    def test_tests_left_out_judge_nothing(self):
        done, none = "test result: ok. {} passed; 0 failed; {} ignored\n", "test result: ok. 0 passed; 0 failed; 0 ignored\n"
        self.check("cargo test", 0, none + done.format(4, 0) + none, "pass")
        self.check("cargo test", 0, none, "not judged")
        self.check("cargo test", 0, done.format(0, 4) + done.format(11, 0), "not judged")
        self.check("cargo test", 0, done.format(11, 0) + done.format(3, 1), "not judged")

    def test_a_panic_in_the_core_is_the_faults(self):
        self.check("SingleStepTests sample", 101, CORE.format("src/alu.rs"), "fail")
        self.check("SingleStepTests sample", 101, CORE.format("src/bin/sst.rs"), "not judged")
        self.check("SingleStepTests sample", 101, CORE.format("/registry/serde_json/src/state.rs"), "not judged")

    def test_a_check_that_did_not_end_judges_nothing(self):
        for check in seeded_faults.PASSED:
            for code in (1, 2, 101, 137, -9):
                self.check(check, code, "", "not judged")
        self.check("lockstep scenarios", 1, "jam: rust failed (exit -9): \n10 of 11 scenarios identical\n", "not judged")
        self.check("lockstep scenarios", 1, "jam: rust wrote 3 boundaries of 40\n10 of 11 scenarios identical\n", "not judged")
        self.check("cargo test", 101, TESTS.format("jam: the trace program failed"), "not judged")
        self.check("cargo test", 101, "error: could not compile\n", "not judged")
        self.check("cargo test", 101, TESTS.format("No space left on device"), "not judged")


class Runner(unittest.TestCase):
    def test_a_time_limit_leaves_no_process(self):
        with tempfile.TemporaryDirectory() as folder:
            mark = Path(folder) / "alive"
            code, _, _ = seeded_faults.run(["bash", "-c", f"(sleep 1.5; touch {mark}) & wait"], 0.5)
            time.sleep(1.5)
            self.assertIsNone(code)
            self.assertFalse(mark.exists())

    def start(self, *arguments):
        return subprocess.run(
            [sys.executable, str(SCRIPTS / "seeded_faults.py"), *arguments],
            capture_output=True, text=True, check=False,
        )  # fmt: skip

    def test_an_unknown_or_empty_selection_is_refused(self):
        for name in ("", "no-such-fault"):
            self.assertEqual(self.start("--vectors", ".", "--dormann", ".", "--only", name).returncode, 2)

    def test_missing_input_is_not_run(self):
        with tempfile.TemporaryDirectory() as empty:
            ended = self.start("--vectors", empty, "--dormann", empty)
        self.assertEqual(ended.returncode, 2)
        self.assertIn("NOT RUN", ended.stdout)


class Judge(unittest.TestCase):
    """The whole of judge() but the build, on stand-in programs that really run."""

    ARGS = SimpleNamespace(work=Path("/work"), vectors=Path("/v"), dormann=Path("/d"), python="python", jobs=3)
    SST = "echo '6502: {0} / 25600 cases'; echo 'nes6502: 25600 passed, 0 failed / 25600 cases'; exit {1}"

    def judge(self, script, limit=30.0):
        only = {"SingleStepTests sample": ["bash", "-c", script]}
        with mock.patch.object(seeded_faults, "build", return_value=""), \
                mock.patch.object(seeded_faults, "commands", return_value=only):  # fmt: skip
            return seeded_faults.judge(TREE, "x", self.ARGS, dict.fromkeys(only, limit), {})

    def test_what_a_judge_that_really_runs_comes_to(self):
        self.assertEqual(self.judge(self.SST.format("25600 passed, 0 failed", 0)), "MISSED")
        self.assertEqual(self.judge(self.SST.format("25599 passed, 1 failed", 1)), "caught by SingleStepTests sample")
        for script, limit, why in (
            ("echo '6502: 1 passed, 9 failed / 25600 cases'; kill -9 $$", 30.0, "killed"),
            ("sleep 30", 0.3, "past 0 s"),
            ("ulimit -v 200000; exec python3 -c 'bytearray(1 << 30)'", 30.0, "MemoryError"),
            ("exec cat /nonexistent/a9.json", 30.0, "No such file"),
        ):
            said = self.judge(script, limit)
            self.assertTrue(said.startswith("NOT JUDGED (SingleStepTests sample: ") and why in said, (script, said))

    def test_jobs_bounds_every_check(self):
        commands = seeded_faults.commands(TREE, "x", self.ARGS)
        self.assertEqual(list(commands), list(seeded_faults.PASSED))
        for check, option in (("SingleStepTests sample", "--jobs"), ("lockstep scenarios", "--jobs"),
                              ("cargo test", "-j"), ("cargo test", "--test-threads")):  # fmt: skip
            command = commands[check]
            self.assertEqual(command[command.index(option) + 1], "3", check)
        with mock.patch.object(seeded_faults, "run", return_value=(0, "", 0.0)) as run:
            seeded_faults.build(TREE, Path("/work/target"), 3)
        for call in run.call_args_list:
            command = call.args[0]
            self.assertEqual(command[command.index("-j") + 1], "3")


if __name__ == "__main__":
    unittest.main()
