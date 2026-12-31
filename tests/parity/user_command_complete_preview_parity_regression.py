#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""nvim_create_user_command with function `complete`/`preview` (BUG-D1-001), and the
(arglead, cmdline, pos) a Lua `complete` gets with the cursor mid-word, rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
local out = {}
out.complete_ok = pcall(vim.api.nvim_create_user_command, "D1Comp", function() end,
  { nargs = 1, complete = function() return { "alpha", "beta" } end })
out.completion = vim.fn.getcompletion("D1Comp ", "cmdline")
out.preview_ok = pcall(vim.api.nvim_create_user_command, "D1Prev", function() end,
  { nargs = 1, preview = function() return 0 end })
vim.api.nvim_create_user_command("D1Mid", function() end,
  { nargs = "*", complete = function(a, l, p) out.mid = { a, l, p } return {} end })
vim.api.nvim_feedkeys(vim.keycode(":D1Mid foo bar" .. string.rep("<Left>", 5) .. "<Tab><C-c>"), "xt", false)
vim.fn.writefile({ vim.fn.json_encode(out) }, vim.env.PARITY_RESULT)
"""

# Official Neovim 0.12.6 passes the whole pattern and line to a Lua `complete`
# function even with the cursor mid-word (`:D1Mid fo|o bar<Tab>`).
EXPECTED = {
    "complete_ok": True,
    "completion": ["alpha", "beta"],
    "preview_ok": True,
    "mid": ["foo bar", "D1Mid foo bar", 8],
}


def check(got: dict) -> list[str]:
    return [] if got == EXPECTED else [f"rvim: expected {EXPECTED}, got {got}"]


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE, check=check))
