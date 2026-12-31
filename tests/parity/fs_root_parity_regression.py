#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.fs.root(): ordered markers, marker groups, predicates, buffers, rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
vim.cmd.edit("outer/inner/source.lua")
local file_buf = vim.api.nvim_get_current_buf()
local special = vim.api.nvim_create_buf(false, true)
vim.api.nvim_buf_set_name(special, vim.fn.getcwd() .. "/outer/inner/scratch")
local pred = function(name, dir)
  return name == "stylua.toml" and vim.fs.basename(dir) == "outer"
end
local file = "./outer/inner/source.lua"
local cases = {
  priority = {0, {"stylua.toml", ".git"}},
  reverse_priority = {file, {".git", "stylua.toml"}},
  vector_priority = {file, {"stylua.toml", ".git"}},
  group_priority = {0, {{"stylua.toml", ".luarc.json"}, ".git"}},
  group_proximity = {file, {{"stylua.toml", ".git"}}},
  group_fallback = {file, {{"missing"}, ".git"}},
  predicate = {file, pred},
  predicate_priority = {file, {pred, ".git"}},
  explicit_buffer = {file_buf, "stylua.toml"},
  special_buffer = {special, ".git"},
  no_match = {file, {"missing"}},
  empty_markers = {file, {}},
}
local results = {}
for name, args in pairs(cases) do
  local ok, found = pcall(vim.fs.root, unpack(args))
  results[name] = ok and (found or vim.NIL) or {error = tostring(found)}
end
vim.fn.writefile({vim.json.encode(results)}, vim.env.PARITY_RESULT)
"""


def main() -> int:
    with tempfile.TemporaryDirectory(prefix="fs-root-parity-") as td:
        cwd = Path(td).resolve()
        outer = cwd / "outer"
        inner = outer / "inner"
        (inner / ".git").mkdir(parents=True)
        (outer / "stylua.toml").touch()
        (inner / "source.lua").touch()
        # Fixed expectations from the original test (Neovim 0.12.6 behaviour).
        expected = {
            "priority": str(outer), "reverse_priority": str(inner), "vector_priority": str(outer),
            "group_priority": str(outer), "group_proximity": str(inner), "group_fallback": str(inner),
            "predicate": str(outer), "predicate_priority": str(outer), "explicit_buffer": str(outer),
            "special_buffer": None, "no_match": None, "empty_markers": None,
        }

        def check(got: dict) -> list[str]:
            return [f"{k}: expected {v!r}, got {got.get(k)!r}" for k, v in expected.items() if got.get(k) != v]

        return compare(Path(__file__).stem, PROBE, cwd=cwd, check=check)


if __name__ == "__main__":
    raise SystemExit(main())
