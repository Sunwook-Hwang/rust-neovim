#!/usr/bin/env python3
"""Contract test for B8: `command/` and `arglist/` move from reovim-state into the L4
crate `reovim-command`; state reaches them only through `reovim_upcall_l4e_*` downcalls."""
import re
import sys
from pathlib import Path

from _core_crates import below_the_facade

ROOT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent

MOVED = ("arglist", "arglist.rs", "command", "command.rs")


def main() -> None:
    core = ROOT / "crates/core/src"
    cmd = ROOT / "crates/command/src"
    for rel in MOVED:
        assert (cmd / rel).exists(), f"crates/command/src/{rel} must exist"
        assert not (core / rel).exists(), f"crates/core/src/{rel} must be moved to crates/command"

    state = (core / "state.rs").read_text()
    for mod in ("command", "arglist"):
        assert not re.search(rf"^pub mod {mod};", state, re.M), f"state.rs still declares {mod}"

    # reovim-state cannot see reovim-command.
    upward = re.compile(r"crate::(command|arglist)::")
    for path in below_the_facade(core):
        m = upward.search(path.read_text())
        assert m is None, f"{path.relative_to(ROOT)} still refers to moved L4 code: {m.group(0)}"

    # Every downcall into command/arglist is defined once, in reovim-command, and type-checked.
    defs = (cmd / "upcall_exports.rs").read_text()
    state_defs = (core / "upcall_exports_l4.rs").read_text()
    checks = (core / "upcall_checks_l4_eval.rs").read_text() + (
        core / "upcall_checks_l4_eval_b8.rs"
    ).read_text()
    names = re.findall(r"e!\(\s*(reovim_upcall_l4e_\w+),", defs)
    assert len(names) <= 90, f"expected command downcalls in reovim-command not to grow past 90, got {len(names)}"
    for name in names:
        assert name not in state_defs, f"{name} must be defined once (not in upcall_exports_l4)"
        assert re.search(rf"\bc+!\(\s*{name},", checks), f"{name} must be type-checked"

    # The generated ex-command table lives in state so its build script can emit it.
    assert (core / "ex_cmds_table.rs").exists()
    assert "pub use reovim_command::{arglist, command};" in (core / "lib.rs").read_text()

    print(f"crate_split_command_move_contract: OK ({len(names)} downcalls)")


if __name__ == "__main__":
    main()
