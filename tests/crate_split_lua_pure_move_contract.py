#!/usr/bin/env python3
"""Contract test for Track B PR B1b-3: `L7 reovim-lua` extracted into `crates/lua`
with its own `build.rs` (R6) and zero Lua sources remaining in `crates/core/src/lua`.

# mode: static source contract; no editor binary launched
"""

from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def test_reovim_lua_extracted():
    lua_toml = ROOT / "crates/lua/Cargo.toml"
    assert lua_toml.is_file(), "Missing crates/lua/Cargo.toml"
    assert 'name = "reovim-lua"' in lua_toml.read_text()
    assert (ROOT / "crates/lua/build.rs").is_file(), "Missing crates/lua/build.rs (R6)"
    assert (ROOT / "crates/lua/src/lib.rs").is_file(), "Missing crates/lua/src/lib.rs"
    assert (ROOT / "crates/lua/src/lua.rs").is_file(), "Missing crates/lua/src/lua.rs"
    assert (ROOT / "crates/lua/src/lua").is_dir(), "Missing crates/lua/src/lua/"
    assert (ROOT / "crates/lua/src/mpack/lua.rs").is_file(), "Missing crates/lua/src/mpack/lua.rs"

    assert not (ROOT / "crates/core/src/lua.rs").exists(), "crates/core/src/lua.rs must be moved"
    assert not (ROOT / "crates/core/src/lua").exists(), "crates/core/src/lua/ must be moved"
    assert not (ROOT / "crates/core/src/mpack/lua.rs").exists(), "crates/core/src/mpack/lua.rs must be moved"

    core_toml = (ROOT / "crates/core/Cargo.toml").read_text()
    assert "reovim-lua" in core_toml, "crates/core/Cargo.toml must depend on reovim-lua"


if __name__ == "__main__":
    test_reovim_lua_extracted()
    print("crate_split_lua_pure_move_contract: OK")
