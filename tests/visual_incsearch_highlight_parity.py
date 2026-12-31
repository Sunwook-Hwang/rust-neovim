#!/usr/bin/env python3
"""While a pattern is typed in Visual mode, the selected text keeps the Visual colour; outside of the
selection the matches show, as in nvim (#541). C's `!highlight_match` had become a bitwise NOT, which
is always true for a count.

Usage: python3 tests/visual_incsearch_highlight_parity.py target/release/rvi
"""
import argparse
import re
from pathlib import Path

from _editor_env import oracle_path
from _long_line import compare

ROOT = Path(__file__).resolve().parents[1]

MATRIX = r"""
for _, hlsearch in ipairs { true, false } do
  for _, selection in ipairs { 'inclusive', 'exclusive' } do
    for _, typed in ipairs {
      { 'v', '/end' }, { 'V', '/end' }, { 'V', '/end', '<C-g>' }, { '<C-v>', '/end' }, { 'v', '/end', '<CR>' },
      { 'Gv', '?end' }, { 'Gv', '?end', '<C-g>' }, { '/end' }, { '/end', '<C-g>' }, { '/end', '<Esc>' },
      { 'vj', '<Esc>', '/end' }, { ':%s/end/x/gc<CR>' }, { ':%s/end/x' }, { 'v', '/c end' }, { 'v', '/end\\nend' },
    } do
      local child = vim.fn.jobstart({ vim.v.progpath, '--clean', '-n', '--embed' }, { rpc = true })
      local function call(...) return vim.rpcrequest(child, ...) end
      call('nvim_ui_attach', 60, 10, { rgb = true })
      while call('nvim_eval', 'v:vim_did_enter') == 0 do vim.uv.sleep(5) end
      call('nvim_exec_lua', [[
        local hlsearch, selection = ...
        vim.o.laststatus = 0
        vim.o.hlsearch, vim.o.selection, vim.o.incsearch = hlsearch, selection, true
        vim.api.nvim_set_hl(0, 'Visual', { bg = 0x111111 })
        vim.api.nvim_set_hl(0, 'Search', { bg = 0x222222 })
        vim.api.nvim_set_hl(0, 'IncSearch', { bg = 0x333333 })
        vim.api.nvim_set_hl(0, 'CurSearch', { bg = 0x444444 })
        vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'one two', 'abc end x', 'three end', 'end' })
      ]], { hlsearch, selection })
      local function screen()
        local cells = {}
        for row = 0, 3 do
          for col = 0, 9 do
            local cell = call('nvim__inspect_cell', 1, row, col)
            table.insert(cells, ('%s%s'):format(cell[1], (cell[2] or {}).background or ''))
          end
        end
        return table.concat(cells, ' ')
      end
      -- A request may be answered before the typed keys are: wait until the screen stays the same.
      for _, keys in ipairs(typed) do
        call('nvim_input', keys)
        local last, same = nil, 0
        while same < 6 do
          vim.uv.sleep(15)
          local now = screen()
          last, same = now, now == last and same + 1 or 0
        end
      end
      result[('%s %s %s'):format(hlsearch, selection, table.concat(typed, ' '))] = screen()
      vim.fn.jobstop(child)
    end
  end
end
"""


def bitwise_not_of_a_count() -> int:
    """`!count() != 0` compiles for an integer and is always true: C's `!` there is `== 0`."""
    found = [f"{path.relative_to(ROOT)}:{number}: {line.strip()}"
             for path in sorted((ROOT / "crates").rglob("*.rs"))
             for number, line in enumerate(path.read_text(encoding="utf-8", errors="replace").splitlines(), 1)
             if re.search(r"![A-Za-z_][\w:]*\(\) [!=]= 0\b", line)]
    for line in found:
        print(f"FAIL bitwise NOT of a count: {line}")
    return len(found)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda path: str(Path(path).resolve()))
    binary, oracle, failures = parser.parse_args().binary, oracle_path(), bitwise_not_of_a_count()
    if oracle:
        failures += compare(binary, oracle, MATRIX)
    else:
        print("SKIP: no nvim 0.12.6 to compare with")
    print("FAIL" if failures else "PASS")
    return bool(failures)


if __name__ == "__main__":
    raise SystemExit(main())
