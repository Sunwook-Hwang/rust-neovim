#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.hl.priorities, vim.hl.range (charwise, linewise, timeout clear) and vim.hl.on_yank,
rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
local api = vim.api
local buf = api.nvim_create_buf(false, true)
api.nvim_buf_set_lines(buf, 0, -1, false, { "alpha beta gamma", "second line here", "third line" })
local function marks(ns)
  local out = {}
  for _, m in ipairs(api.nvim_buf_get_extmarks(buf, ns, 0, -1, { details = true })) do
    out[#out + 1] = { row = m[2], col = m[3], end_row = m[4].end_row, end_col = m[4].end_col,
                      hl_group = m[4].hl_group, priority = m[4].priority }
  end
  return out
end
local ns1 = api.nvim_create_namespace("hl_test_1")
vim.hl.range(buf, ns1, "Search", { 0, 0 }, { 0, 5 }, { regtype = "v", inclusive = false, priority = 150 })
local ns2 = api.nvim_create_namespace("hl_test_2")
vim.hl.range(buf, ns2, "IncSearch", { 0, 2 }, { 1, 4 }, { regtype = "V" })
local ns3 = api.nvim_create_namespace("hl_test_3")
local _, clear = vim.hl.range(buf, ns3, "Visual", { 2, 0 }, { 2, 5 }, { timeout = 5000 })
local before_clear = #api.nvim_buf_get_extmarks(buf, ns3, 0, -1, {})
clear()
vim.fn.writefile({ vim.json.encode({
  prio = vim.hl.priorities,
  v = marks(ns1),
  V = marks(ns2),
  before_clear = before_clear,
  cleared = #api.nvim_buf_get_extmarks(buf, ns3, 0, -1, {}),
  onyank_fn = type(vim.hl.on_yank) == "function",
}) }, vim.env.PARITY_RESULT)
"""


def check(got: dict) -> list[str]:
    return [] if got["v"] and got["V"] and got["before_clear"] == 1 else [f"rvim made no highlights: {got}"]


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE, check=check))
