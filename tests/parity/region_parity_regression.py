#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.region() byte ranges (charwise, linewise, blockwise, marks, multibyte), rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
local api = vim.api
local block = string.char(22) .. "2"
api.nvim_buf_set_lines(0, 0, -1, false, {"abcdef", "한글😀", "x", "한x", ""})
api.nvim_buf_set_mark(0, "a", 2, 0, {})
api.nvim_buf_set_mark(0, "b", 2, 3, {})
local cases = {
  exclusive = {{0, 1}, {0, 2}, "v", false, {0}},
  inclusive = {{0, 1}, {0, 2}, "v", true, {0}},
  korean = {{1, 0}, {1, 3}, "v", true, {1}},
  emoji = {{1, 3}, {1, 6}, "v", true, {1}},
  reversed = {{2, 0}, {1, 3}, "v", true, {1, 2}},
  linewise = {{1, 6}, {3, 0}, "V", false, {1, 2, 3}},
  block = {{1, 3}, {4, 0}, block, false, {1, 2, 3, 4}},
  marks = {"'a", "'b", "v", true, {1}},
  mixed = {"'a", {1, 3}, "v", false, {1}},
  missing = {"'z", "'b", "v", true, {}},
}
local function measure(case)
  local a, b, regtype, inclusive, rows = unpack(case)
  local result = vim.region(0, a, b, regtype, inclusive)
  if #rows == 0 then return {vim.tbl_count(result)} end
  return vim.tbl_map(function(row) return result[row] end, rows)
end
local results = {}
for name, case in pairs(cases) do
  local ok, result = pcall(measure, case)
  results[name] = ok and result or {error = tostring(result)}
end
vim.fn.writefile({vim.json.encode(results)}, vim.env.PARITY_RESULT)
"""

# Fixed expectations from the original test (Neovim 0.12.6 output).
EXPECTED = {
    "exclusive": [[1, 2]], "inclusive": [[1, 3]], "korean": [[0, 6]], "emoji": [[3, 10]],
    "reversed": [[3, -1], [0, 1]], "linewise": [[0, -1], [0, -1], [0, -1]],
    "block": [[3, 10], [1, 2], [3, 5], [1, 1]], "marks": [[0, 6]], "mixed": [[0, 3]], "missing": [0],
}


def check(got: dict) -> list[str]:
    return [f"{k}: expected {v!r}, got {got.get(k)!r}" for k, v in EXPECTED.items() if got.get(k) != v]


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE, check=check))
