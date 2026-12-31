#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""`:Inspect` (vim.show_pos) on a tree-sitter highlighted Lua string, and `:Inspect` run from a
Lua user-command callback, rvim vs official Neovim.

Kept from the Steel-era nested_eval_inspect test: its fixed expected `:Inspect` text came from
Lua mode; the Steel re-entry cases went away with the Steel engine.
"""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

EXPECTED = "Treesitter\n  - @string.lua links to String   priority: 100   language: lua"

PROBE = r"""
vim.cmd("filetype plugin indent on")
vim.cmd("silent edit! " .. vim.fn.fnameescape(vim.env.INSPECT_SAMPLE))
vim.treesitter.start()
vim.treesitter.get_parser():parse(true)
vim.fn.search("require")
vim.api.nvim_create_user_command("NestedInspect", function() vim.cmd("Inspect") end, {})
local function capture(cmd) return vim.trim(vim.api.nvim_exec2("silent " .. cmd, { output = true }).output) end
vim.fn.writefile({ vim.json.encode({ inspect = capture("Inspect"), nested = capture("NestedInspect") }) },
  vim.env.PARITY_RESULT)
"""


def check(got: dict) -> list[str]:
    return [f"rvim {k}: expected {EXPECTED!r}, got {v!r}" for k, v in got.items() if v != EXPECTED]


def main() -> int:
    with tempfile.TemporaryDirectory(prefix="inspect-parity-") as td:
        sample = Path(td).resolve() / "sample.lua"
        sample.write_text('local s = "require me"\nreturn s\n', encoding="utf-8")
        return compare(Path(__file__).stem, PROBE, env={"INSPECT_SAMPLE": str(sample)}, check=check)


if __name__ == "__main__":
    raise SystemExit(main())
