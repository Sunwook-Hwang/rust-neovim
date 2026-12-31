#!/usr/bin/env python3
"""The search count and forward searches in a file of any size equal nvim's, and one search costs what
the way to its match costs, not what the size of the file costs (#542). A search in a file of more
than 16,384 lines listed every block and started threads, so the count ran into its 40 ms limit.

Usage: python3 tests/search_count_large_file_parity.py target/release/rvi
"""
import sys
from pathlib import Path

from _editor_env import oracle_path
from _long_line import compare, instructions

MATRIX = r"""
for _, size in ipairs { 10, 1000, 1100, 16000, 16500, 40000 } do
  local text = {}
  for i = 1, size do text[i] = ('foo bar %d%s'):format(i, i % 700 == 0 and ' Rare' or '') end
  for _, pattern in ipairs { 'foo', 'Rare', '\\crare', 'ba[r]', '^foo', '5$', 'bar 9\\+ Rare', 'none', 'o' } do
    vim.cmd('silent! %bwipeout!')
    vim.api.nvim_buf_set_lines(0, 0, -1, false, text)
    local row = {}
    local function add(options)
      local ok, count = pcall(vim.fn.searchcount, options)
      table.insert(row, ok and { count.current, count.total, count.incomplete, count.exact_match } or count)
    end
    for _, start in ipairs { 1, math.floor(size / 2), size } do
      for _, flags in ipairs { 'W', 'bW', 'w', 'bw', 'cW', 'n' } do
        vim.fn.cursor(start, 5)
        for _ = 1, 3 do table.insert(row, vim.fn.searchpos(pattern, flags)) end
      end
      vim.fn.cursor(start, 1)
      table.insert(row, vim.fn.searchpos(pattern, 'W', math.min(size, start + 90)))
      table.insert(row, vim.fn.searchpos(pattern, 'bW', math.max(1, start - 90)))
    end
    vim.fn.setreg('/', pattern)
    vim.fn.cursor(1, 1)
    add { recompute = true, timeout = 0 }
    add { recompute = true, timeout = 0, maxcount = 5 }
    add { recompute = true, timeout = 0, maxcount = 0 }
    for _, key in ipairs { 'n', 'n', 'N', '*', 'G', 'N', 'n' } do
      vim.cmd('silent! normal! ' .. key)
      table.insert(row, vim.fn.getpos('.'))
      add { recompute = true, timeout = 0 }
    end
    result[size .. ' ' .. pattern] = row
  end
end
"""

SEARCHES = """
local text = {}
for i = 1, 20000 do text[i] = 'foo bar ' .. i end
vim.api.nvim_buf_set_lines(0, 0, -1, false, text)
for _ = 1, count do vim.fn.cursor(1, 1) for _ = 1, 100 do vim.fn.search('foo', 'W') end end
"""


def main() -> int:
    binary, oracle, failures = str(Path(sys.argv[1]).resolve()), oracle_path(), 0
    if oracle:
        failures += compare(binary, oracle, MATRIX)
    else:
        print("SKIP: no nvim 0.12.6 to compare with")
    if sys.platform == "darwin":
        base, many = (instructions(binary, f"local count = {count}\n{SEARCHES}") for count in (0, 30))
        cost = (many - base) / 3000
        # A list of all blocks alone is over a million instructions in a debug build.
        print(f"search('foo') in 20,000 lines: {cost:,.0f} instructions")
        failures += cost > 300_000
    print("FAIL" if failures else "PASS")
    return bool(failures)


if __name__ == "__main__":
    raise SystemExit(main())
