#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.range.* (new, cursor, extmark, lsp, eq, is_empty, has, intersect, to_lsp,
to_extmark, to_cursor), rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
local api = vim.api
local buf = api.nvim_create_buf(false, true)
api.nvim_buf_set_lines(buf, 0, -1, false, { "hello world", "a😀b한c", "last line" })
local out = {}
local ok, err = pcall(function()
  local r1 = vim.range.new(buf, 0, 2, 1, 5)
  local r2 = vim.range.new(buf, 1, 0, 2, 4)
  local r_empty = vim.range.new(buf, 1, 3, 1, 3)
  local r_cur = vim.range.cursor(buf, { 1, 2 }, { 2, 5 })
  local r_ext = vim.range.extmark(buf, 0, 0, 3, 0)
  local r_lsp = vim.range.lsp(buf, { start = { line = 0, character = 2 }, ["end"] = { line = 1, character = 3 } }, "utf-16")
  local inter = r1:intersect(r2)
  local dis = vim.range.new(buf, 0, 0, 0, 2):intersect(r2)
  local sr, sc, er, ec = r_ext:to_extmark()
  local csr, csc, cer, cec = r1:to_cursor()
  out = {
    r1 = { r1.start_row, r1.start_col, r1.end_row, r1.end_col },
    r_cur_eq = r1 == r_cur,
    is_empty_false = r1:is_empty(),
    is_empty_true = r_empty:is_empty(),
    has_inner_range = r1:has(vim.range.new(buf, 0, 3, 1, 2)),
    has_outer_false = r1:has(r2),
    has_empty_at_edge = r1:has(vim.range.new(buf, 0, 2, 0, 2)),
    intersect_some = inter and { inter.start_row, inter.start_col, inter.end_row, inter.end_col } or false,
    intersect_none = dis == nil,
    to_lsp16 = r1:to_lsp("utf-16"),
    from_lsp16 = { r_lsp.start_row, r_lsp.start_col, r_lsp.end_row, r_lsp.end_col },
    to_extmark = { sr, sc, er, ec },
    to_cursor = { csr, csc, cer, cec },
  }
end)
if not ok then out = { error = tostring(err) } end
vim.fn.writefile({ vim.json.encode(out) }, vim.env.PARITY_RESULT)
"""


def check(got: dict) -> list[str]:
    return [f"rvim error: {got['error']}"] if "error" in got else []


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE, check=check))
