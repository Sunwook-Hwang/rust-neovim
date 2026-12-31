#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.fs.find() upward search, rvim vs official Neovim.

Covers string and list markers, `type` ("file", "directory", omitted), `limit` (1, 2,
math.huge), `stop` (including `stop == path`), starting from a file vs a directory,
symlinks to a file, to a directory and dangling, and a predicate.
"""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
local root = vim.fn.getcwd()
local top, mid = root .. "/top", root .. "/top/mid"
local leaf = mid .. "/leaf"
local leaf_file = leaf .. "/main.rs"
local F = vim.fs.find
local cases = {
  markers_file_limit1 = function() return F({"Cargo.toml", "Makefile"}, {path = leaf, upward = true, type = "file", limit = 1}) end,
  markers_file_limit2 = function() return F({"Cargo.toml", "Makefile"}, {path = leaf, upward = true, type = "file", limit = 2}) end,
  markers_file_unlimited_stop_root = function() return F({"Cargo.toml", "Makefile"}, {path = leaf, upward = true, stop = root, type = "file", limit = math.huge}) end,
  markers_dir_hits_mid_cargo = function() return F("Cargo.toml", {path = leaf, upward = true, type = "directory", limit = 1}) end,
  markers_any_type_hits_mid_cargo = function() return F("Cargo.toml", {path = leaf, upward = true, limit = 2, stop = root}) end,
  stop_at_mid_blocks_mid_and_top = function() return F({"Cargo.toml", "Makefile"}, {path = leaf, upward = true, stop = mid, type = "file", limit = 1}) end,
  stop_equals_start_still_searches_start = function() return F("Makefile", {path = mid, upward = true, stop = mid, type = "file", limit = 1}) end,
  start_from_file_path = function() return F("Makefile", {path = leaf_file, upward = true, type = "file", limit = 1}) end,
  symlink_to_file_matches_file = function() return F("sym_file", {path = leaf, upward = true, type = "file", limit = 1}) end,
  symlink_to_dir_matches_dir = function() return F("sym_dir", {path = leaf, upward = true, type = "directory", limit = 1}) end,
  broken_symlink_not_matched = function() return F("sym_broken", {path = leaf, upward = true, stop = mid, limit = 1}) end,
  predicate_fallback = function() return F(function(n) return n == "Makefile" end, {path = leaf, upward = true, type = "file", limit = 1}) end,
}
local results = {}
for name, fn in pairs(cases) do
  local ok, v = pcall(fn)
  results[name] = ok and v or {error = tostring(v)}
end
vim.fn.writefile({vim.json.encode(results)}, vim.env.PARITY_RESULT)
"""


def main() -> int:
    with tempfile.TemporaryDirectory(prefix="fs-find-parity-") as td:
        root = Path(td).resolve()
        tree = root / "top" / "mid" / "leaf"
        tree.mkdir(parents=True)
        (root / "top" / "Cargo.toml").write_text("top\n")
        (root / "top" / "Makefile").write_text("top-make\n")
        (root / "top" / "mid" / "Cargo.toml").mkdir()  # a directory with a marker's name
        (root / "top" / "mid" / "Makefile").write_text("mid-make\n")
        (root / "real_marker.txt").write_text("real\n")
        (root / "real_dir").mkdir()
        (tree / "sym_file").symlink_to(root / "real_marker.txt")
        (tree / "sym_dir").symlink_to(root / "real_dir")
        (tree / "sym_broken").symlink_to(root / "does_not_exist")
        (tree / "main.rs").write_text("fn main() {}\n")

        def check(got: dict) -> list[str]:
            return [] if got.get("start_from_file_path") == [str(root / "top/mid/Makefile")] else [
                f"start_from_file_path: rvim={got.get('start_from_file_path')!r}"]

        return compare(Path(__file__).stem, PROBE, cwd=root, check=check)


if __name__ == "__main__":
    raise SystemExit(main())
