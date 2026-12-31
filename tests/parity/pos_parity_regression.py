#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.pos.* (new, cursor, extmark, lsp, offset, to_cursor, to_extmark, to_lsp, to_offset,
eq, lt) on a multibyte buffer, rvim vs official Neovim."""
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
local out
local ok, err = pcall(function()
  local p1 = vim.pos.new(buf, 1, 5)
  local p2 = vim.pos.cursor(buf, { 2, 5 })
  local p3 = vim.pos.extmark(buf, 3, 0)
  local p_lsp16 = vim.pos.lsp(buf, { line = 1, character = 3 }, "utf-16")
  local p_lsp32 = vim.pos.lsp(buf, { line = 1, character = 3 }, "utf-32")
  local off = p1:to_offset()
  local p_off = vim.pos.offset(buf, off)
  local er, ec = p3:to_extmark()
  local cr, cc = p1:to_cursor()
  out = {
    p1 = { p1.buf == buf, p1.row, p1.col },
    p2 = { p2.buf == buf, p2.row, p2.col },
    to_cursor = { cr, cc },
    to_extmark = { er, ec },
    to_lsp16 = p1:to_lsp("utf-16"),
    to_lsp32 = p1:to_lsp("utf-32"),
    to_lsp8 = p1:to_lsp("utf-8"),
    from_lsp16 = { p_lsp16.row, p_lsp16.col },
    from_lsp32 = { p_lsp32.row, p_lsp32.col },
    to_offset = off,
    from_offset = { p_off.row, p_off.col },
    eq = p1 == p2,
    lt = p1 < p3,
  }
end)
if not ok then out = { error = tostring(err) } end
vim.fn.writefile({ vim.json.encode(out) }, vim.env.PARITY_RESULT)
"""


def check(got: dict) -> list[str]:
    return [f"rvim error: {got['error']}"] if "error" in got else []


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE, check=check))
