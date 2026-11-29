#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""A/B two builds of the core's bench on this shared machine: alternate them on
one pinned CPU and compare each side's best.

    ab.py BIN_A BIN_B [--rounds N] [--cpu N] [WORKLOAD ...]

Each round runs A then B (B then A the next round), each workload a run of
its own; the result is A's best time over B's best, per workload and overall
(the geometric mean). The best, not the median: on a shared machine other
work only slows a run down, so each side's fastest of many short runs is the
closest to its own speed. The checksums must agree, or the builds do not
compute the same thing and the comparison is refused. An A/A run shows the
noise.
"""

from __future__ import annotations

import argparse
import re
import statistics
import subprocess
import sys

LINE = re.compile(r"^(\w+): .* ([\d.]+) s, [\d.]+ M cycles/s, check ([0-9A-F]{8})$", re.M)


def bench(binary: str, workload: str, cpu: int) -> tuple[float, str]:
    out = subprocess.run(["nice", "taskset", "-c", str(cpu), binary, workload],
                         capture_output=True, text=True, check=True).stdout
    m = LINE.search(out)
    return float(m.group(2)), m.group(3)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("a")
    parser.add_argument("b")
    parser.add_argument("workloads", nargs="*", default=["functional", "decimal", "nes"])
    parser.add_argument("--rounds", type=int, default=10)
    parser.add_argument("--cpu", type=int, default=30)
    args = parser.parse_args()
    ratios = []
    for workload in args.workloads:
        runs = {"a": [], "b": []}
        for r in range(args.rounds):
            order = ["a", "b"] if r % 2 == 0 else ["b", "a"]
            for side in order:
                runs[side].append(bench(getattr(args, side), workload, args.cpu))
        checks = {c for side in runs.values() for _, c in side}
        if len(checks) != 1:
            print(f"{workload}: checksums differ {sorted(checks)}: the builds are not equivalent")
            return 1
        a = min(t for t, _ in runs["a"])
        b = min(t for t, _ in runs["b"])
        ratios.append(a / b)
        print(f"{workload}: A {a:.4f} s, B {b:.4f} s, x{a / b:.3f}", flush=True)
    print(f"overall x{statistics.geometric_mean(ratios):.3f} (geometric mean, {args.rounds} rounds each)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
