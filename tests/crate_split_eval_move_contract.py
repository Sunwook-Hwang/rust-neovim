#!/usr/bin/env python3
"""Contract test for B7: first L4 `reovim-eval` move (ex_session and the deprecated/testing
builtins, the L4 modules no lower layer calls)."""
import re
import sys
from pathlib import Path

from _core_crates import below_the_facade

ROOT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent

MOVED = (
    "ex_session",
    "ex_session.rs",
    "value/deprecated",
    "value/deprecated.rs",
    "value/testing",
    "value/testing.rs",
)

# Downcalls whose definitions moved with ex_session (all former shims retired).
EVAL_UPCALLS = ()


def main() -> None:
    core = ROOT / "crates/core/src"
    evl = ROOT / "crates/eval/src"
    for rel in MOVED:
        assert (evl / rel).exists(), f"crates/eval/src/{rel} must exist"
        assert not (core / rel).exists(), f"crates/core/src/{rel} must be moved to crates/eval"

    assert not re.search(r"^pub mod ex_session;", (core / "state.rs").read_text(), re.M)
    value = (core / "value.rs").read_text()
    for mod in ("deprecated", "testing"):
        assert not re.search(rf"^pub mod {mod};", value, re.M), f"value.rs still declares {mod}"

    # reovim-state cannot see reovim-eval.
    upward = re.compile(r"crate::ex_session\b|value::(deprecated|testing)\b")
    for path in below_the_facade(core):
        m = upward.search(path.read_text())
        assert m is None, f"{path.relative_to(ROOT)} still refers to moved L4 code: {m.group(0)}"

    defs = (evl / "upcall_exports.rs").read_text()
    checks = (core / "upcall_checks_l4_eval_b7.rs").read_text()
    old_defs = (core / "upcall_exports_l4.rs").read_text()
    for name in EVAL_UPCALLS:
        assert f"e!({name}," in defs, f"{name} must be defined in reovim_eval::upcall_exports"
        assert f"c!({name}," in checks, f"{name} must be type-checked in upcall_checks_l4_eval_b7"
        assert name not in old_defs, f"{name} must be defined once (not in command/upcall_exports)"
    # The facade re-exports ex_session from reovim-eval (alone or in a grouped `use`).
    assert re.search(
        r"^pub use reovim_eval::(?:ex_session;|\{[^}]*\bex_session\b[^}]*\};)",
        (core / "lib.rs").read_text(),
        re.M,
    ), "crates/core/src/lib.rs must re-export reovim_eval::ex_session"

    print("crate_split_eval_move_contract: OK")


if __name__ == "__main__":
    main()
