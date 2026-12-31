#!/usr/bin/env python3
"""Contract test for B6: L5 `reovim-edit` move (input, cursor, normal mode, operators, marks,
indent/cindent, text objects/format, retired state/cmdhist tables)."""
import re
import sys
from pathlib import Path

from _core_crates import facade_only

ROOT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent

MOVED = (
    "cursor",
    "cursor.rs",
    "input",
    "input.rs",
    "foundations/state_retired.rs",
    "value/cindent",
    "value/cindent.rs",
    "value/edit_upcall_exports.rs",
    "value/indent",
    "value/indent.rs",
    "value/indent_options.rs",
    "value/marks.rs",
    "value/marks_retired.rs",
    "value/normal_events.rs",
    "value/normal_mode",
    "value/normal_mode.rs",
    "value/operators.rs",
    "value/operators_retired.rs",
    "value/textformat",
    "value/textformat.rs",
    "value/textobject.rs",
    "value/textobject_retired.rs",
)

# Last L1-L4 -> L5 refs, now link-time downcalls (decl in reovim-state, def in reovim-edit).
B6_UPCALLS = (
    "reovim_upcall_l5i_nm_op_pending",
    "reovim_upcall_l5i_st_virtual_active",
    "reovim_upcall_l5i_st_get_mode",
    "reovim_upcall_l5i_st_get_was_safe_state",
    "reovim_upcall_l5i_h_get_history_arg",
    "reovim_upcall_l5e_m_get_global_marks",
    "reovim_upcall_l5e_m_get_buf_local_marks",
)

TABLE_CALLBACKS = (
    "did_set_completefunc",
    "did_set_omnifunc",
    "did_set_thesaurusfunc",
    "did_set_operatorfunc",
)


def main() -> None:
    core = (ROOT / "crates/core/src").resolve()
    edit = ROOT / "crates/edit/src"
    for rel in MOVED:
        assert (edit / rel).exists(), f"crates/edit/src/{rel} must exist"
        assert not (core / rel).exists(), f"crates/core/src/{rel} must be moved to crates/edit"

    state = (core / "state.rs").read_text()
    for mod in ("input", "cursor"):
        assert not re.search(rf"^pub mod {mod};", state, re.M), f"state.rs still declares {mod}"
    value = (core / "value.rs").read_text()
    for mod in ("marks", "indent", "cindent", "operators", "normal_mode", "textobject"):
        assert not re.search(rf"^pub mod {mod};", value, re.M), f"value.rs still declares {mod}"

    # reovim-state must not name the moved L5 modules (it cannot see reovim-edit).
    upward = re.compile(
        r"crate::(input|cursor)::|crate::value::(marks|indent|cindent|operators|normal_mode|"
        r"textformat|textobject)\b|foundations::(state|cmdhist)_retired"
    )
    for path in set(core.rglob("*.rs")) - facade_only(core):
        text = path.read_text()
        m = upward.search(text)
        assert m is None, f"{path.relative_to(ROOT)} still refers to moved L5 code: {m.group(0)}"

    lib = (ROOT / "crates/core/src/lib.rs").read_text()
    assert "pub use reovim_edit::{cursor, input, value};" in lib, "core must re-export reovim-edit"
    decls = "".join((core / f).read_text() for f in ("upcalls_l5_input.rs", "upcalls_l5_edit.rs"))
    defs = "".join(
        (edit / f).read_text() for f in ("upcall_exports.rs", "value/edit_upcall_exports.rs")
    )
    checks = "".join(
        (core / f).read_text() for f in ("upcall_checks_l5_input.rs", "upcall_checks_l5_edit.rs")
    )
    for name in B6_UPCALLS:
        assert f"fn {name}(" in decls, f"{name} must be declared in upcalls_l5_*"
        assert f"{name}," in defs, f"{name} must be exported by reovim_edit::upcall_exports"
        assert re.search(rf"\b[cr]!\(\s*{name},", checks), f"{name} must be type-checked in upcall_checks_l5_*"

    # reovim-options' generated table declares these L5 callbacks as `reovim_upcall_opt_<name>`, so
    # reovim-edit must export them that way or the final link fails.
    for name in TABLE_CALLBACKS:
        assert (
            f"table_callback!({name}," in defs or f"table_callback!(safe {name}," in defs
        ), f"{name} must be exported for the option table"

    print("crate_split_edit_move_contract: OK")


if __name__ == "__main__":
    main()
