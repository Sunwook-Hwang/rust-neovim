#!/usr/bin/env python3
"""Contract test for Track B PR B1b-1 (R2): thin `reovim-core` top facade
(`staticlib` + `rlib`, owns features & global allocator) over `reovim-state` (`rlib`).

# mode: static source contract; no editor binary launched
"""

from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def test_r2_core_facade_layout():
    state_toml = ROOT / "crates/state/Cargo.toml"
    core_toml = ROOT / "crates/core/Cargo.toml"
    core_lib = ROOT / "crates/core/src/lib.rs"

    assert state_toml.is_file(), "Missing crates/state/Cargo.toml (reovim-state)"
    st = state_toml.read_text()
    assert 'name = "reovim-state"' in st, "crates/state/Cargo.toml must name reovim-state"
    assert "staticlib" not in st, "reovim-state must not be a staticlib (R2)"

    ct = core_toml.read_text()
    assert 'name = "reovim-core"' in ct, "crates/core/Cargo.toml must keep name reovim-core (R2)"
    assert "staticlib" in ct, "reovim-core must remain staticlib (R2)"
    assert "reovim-state" in ct, "reovim-core facade must depend on reovim-state"

    lines = core_lib.read_text().splitlines()
    assert len(lines) <= 40, f"crates/core/src/lib.rs should be a thin facade (got {len(lines)} lines)"
    assert any("reovim_state" in l for l in lines), "crates/core/src/lib.rs must re-export reovim_state"


if __name__ == "__main__":
    test_r2_core_facade_layout()
    print("crate_split_r2_facade_contract: OK")
