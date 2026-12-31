#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.on_key(): the (key, typed) pairs seen for typed keys (special keys included) and
removal with `vim.on_key(nil, ns)`, rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
local KEYS = vim.api.nvim_replace_termcodes("ifoo<Left>x<Esc>0", true, false, true)
local seen, n = {}, 0
local ns = vim.on_key(function(k, t) table.insert(seen, { k, t }) end)
local counter = vim.on_key(function() n = n + 1 end)
vim.api.nvim_feedkeys(KEYS, "xt", false)
local before = n
vim.on_key(nil, counter)
vim.api.nvim_feedkeys(KEYS, "xt", false)
vim.on_key(nil, ns)
-- Hex-encode so K_SPECIAL bytes compare exactly.
local function hex(s) return (s:gsub(".", function(c) return string.format("%02x", c:byte()) end)) end
local pairs_hex = {}
for i, p in ipairs(seen) do pairs_hex[i] = { hex(p[1]), hex(p[2]) } end
vim.fn.writefile({ vim.json.encode({
  seen = pairs_hex,
  counter_before_removal = before,
  counter_after_removal = n,
  line = vim.api.nvim_get_current_line(),
}) }, vim.env.PARITY_RESULT)
"""


def check(r: dict) -> list[str]:
    if len(r["seen"]) < 14 or r["counter_before_removal"] < 7:
        return [f"rvim saw too few keys: {r}"]
    return []


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE, check=check, env={"LC_ALL": "C"}))
