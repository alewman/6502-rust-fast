#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Write src/execute.rs, the fork's one-level dispatch, from the OPCODES table
in src/dispatch.rs (6502-rust's, generated there from the reference's).

    gen_execute.py [--check]

Each opcode's arm makes its addressing mode's cycles and then its handler, as
dispatch.rs's two matches do, and returns the base cycles; only the modes and
handlers that can add a cycle (Abx, Aby, Izy, the branches) read `extra`.
--check fails if src/execute.rs is not what this would write.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ROW = re.compile(r"/\* ([0-9A-F]{2}) \*/ \(Op::(\w+), Mode::(\w+), (\d+)\),")
MODES = {
    "Imm": "ea_imm", "Zp": "ea_zp", "Zpx": "ea_zpx", "Zpy": "ea_zpy", "Abs": "ea_abs",
    "Abx": "ea_abx", "Aby": "ea_aby", "AbxW": "ea_abx_w", "AbyW": "ea_aby_w",
    "Izx": "ea_izx", "Izy": "ea_izy", "IzyW": "ea_izy_w",
}
EXTRA_MODES = {"Abx", "Aby", "Izy"}
BRANCHES = {"Bcc", "Bcs", "Beq", "Bmi", "Bne", "Bpl", "Bvc", "Bvs"}


def snake(name: str) -> str:
    return re.sub(r"(?<!^)([A-Z])", r"_\1", name).lower()


def generate() -> str:
    rows = ROW.findall((ROOT / "src" / "dispatch.rs").read_text())
    assert len(rows) == 256, len(rows)
    arms = []
    for code, op, mode, cycles in rows:
        handler = f"op_{snake(op)}"
        extra = mode in EXTRA_MODES or op in BRANCHES
        tail = f"{cycles} + self.take_extra()" if extra else cycles
        if mode == "Implied":
            arms.append(f"            0x{code} => {{\n                self.{handler}();\n                {tail}\n            }}")
        else:
            arms.append(
                f"            0x{code} => {{\n                let address = self.{MODES[mode]}();\n"
                f"                self.{handler}(address);\n                {tail}\n            }}"
            )
    return (
        "// SPDX-License-Identifier: MIT\n"
        "//! (fast) The one-level dispatch: one match on the opcode, each arm the\n"
        "//! addressing mode's cycles and then the handler, as `dispatch.rs`'s table\n"
        "//! and two matches make them. Written by `scripts/gen_execute.py` from\n"
        "//! `OPCODES`; do not edit by hand.\n"
        "\n"
        "use crate::core::{Bus, Mos6502};\n"
        "\n"
        "impl<T: Bus> Mos6502<T> {\n"
        "    /// Run the instruction whose opcode has just been fetched; return its cycles.\n"
        "    #[inline]\n"
        "    pub(crate) fn execute_opcode(&mut self, opcode: u8) -> u32 {\n"
        "        match opcode {\n" + "\n".join(arms) + "\n        }\n    }\n}\n"
    )


def main() -> int:
    text = generate()
    out = ROOT / "src" / "execute.rs"
    if "--check" in sys.argv:
        if out.read_text() != text:
            print("src/execute.rs is not what scripts/gen_execute.py writes")
            return 1
        print("src/execute.rs is current")
        return 0
    out.write_text(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
