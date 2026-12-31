#!/usr/bin/env python3
"""Contract test for D1b: zero remaining L1-L5 callers into L6 `api`/`screen`/`grid`/`ui`."""
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parent.parent


def main() -> None:
    lifecycle = (ROOT / "crates/core/src/event/lifecycle.rs").read_text()
    assert "crate::api::" not in lifecycle, "event/lifecycle.rs must not reference crate::api"

    help_rs = (ROOT / "crates/command/src/command/help.rs").read_text()
    assert "mod native;" not in help_rs, "command/help.rs must not own mod native"
    assert not (ROOT / "crates/command/src/command/help/native.rs").exists(), (
        "command/help/native.rs must stay retired: help subjects are read in crates/base/src/help_subject.rs"
    )
    assert (ROOT / "crates/base/src/help_subject.rs").is_file(), (
        "crates/base/src/help_subject.rs must exist"
    )

    host_tables = (ROOT / "crates/core/src/host_tables.rs").read_text()
    for bad in ("crate::api::helpers::helpers_hf::", "crate::api::vim::vim_hf::"):
        assert bad not in host_tables, f"host_tables.rs must not depend on {bad}"

    print("crate_split_ui_final_decouple_contract: OK")


if __name__ == "__main__":
    main()
