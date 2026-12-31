#!/usr/bin/env python3
"""Every step that reads one Ex command, as nvim 0.12.6: modifiers, range, name, bang, argument.

Each line runs with nvim_command(), from a sourced script (which puts the line behind the error) and
in a false :if, and is read by nvim_parse_cmd(). Compared are the errors, the text of the buffer, the
cursor, the messages and what nvim_parse_cmd() gives.

Usage: command_steps_parity.py [rvi-binary]
"""

from __future__ import annotations

import sys
from pathlib import Path

import command_file_options_parity as harness
from _editor_env import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
CASES = r"""
local out = assert(io.open('results', 'w'))
vim.o.swapfile = false
vim.cmd('command! -bar -nargs=* -range -bang Mine let g:mine = [<line1>, <line2>, "<bang>", <q-args>]')
vim.cmd('command! MineOne let g:mine = 1')
vim.cmd('command! MineTwo let g:mine = 2')
vim.cmd('autocmd CmdUndefined Late command! Late let g:mine = "late"')
vim.cmd('autocmd CmdUndefined Never let g:never = 1')
local modifiers = { '', 'silent ', 'silent! ', '  :: ', 'keeppatterns ', '3verbose ', 'tab ', '99tab ', 'filter /a/ ',
  'filter /\\(/ ', 'noautocmd ', 'sandbox ', 'topleft ' }
local ranges = { '', '2', '4,2', '%', '99', '$', "'x", '/three/', '/none/', '1;+1', '-9', ':2:', '2147483648' }
local commands = { '', '|let g:mine = 0', '" text', 'Mine', 'Mine! a b | let g:mine += [1]', 'MineOne x', 'MineO',
  'Min', 'Late', 'Never', 'nosuch arg', 'Nosuch\xc2\xa0arg', 'let g:mine = "a|b" | let g:mine .= "c"', 'echo "a|b" "c', 'echo 1 | echo 2',
  'delete x 2', 'delete 0', 'd|let g:mine = 3', 'print x', 'join!', '>', '>>> |let g:mine = 4', '<<2', 'write >x',
  'write ++nosuch', 'write! ++ff=', 'normal! Aq|r', 'normal! Aa\\\nb\nlet g:mine = 5', 'k', 'ka', 's/e/E/ge|let g:mine = 6',
  's/e/E/zz', '#!nothing', 'copy', 'copy 0', 'move 99', 'smile1', 'quit!x', 'redo x', 'mark', 'if', 'endif', 'set nosuch',
  'global/e/s/e/X/|let g:mine = 7', 'substitute/(/\\=1/', 'let g:none', 'let g:mine = 1 +', 'execute "Mine" "x"', 'wincmd', 'bdelete nosuch', '=', '&&x', '@x', '*x' }

local function reset()
  vim.cmd('silent! only | silent! tabonly')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'one', 'two', 'three', 'four', 'five' })
  vim.api.nvim_win_set_cursor(0, { 3, 1 })
  vim.fn.setreg('x', 'let g:mine = "reg"')
  vim.fn.setreg('/', 'four')
  vim.g.mine = nil
  vim.v.errmsg = ''
end
local function state()
  return { vim.g.mine or vim.NIL, vim.v.errmsg, vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.fn.getcurpos(),
    vim.o.verbose, vim.o.eventignore, vim.fn.winnr('$'), vim.fn.tabpagenr('$'), vim.fn.getreg('/') }
end
local function note(...)
  out:write(vim.json.encode({ ... }), '\n')
end
for _, modifier in ipairs(modifiers) do
  for _, range in ipairs(ranges) do
    for _, command in ipairs(commands) do
      if modifier == '' or range == '' or #command % 3 == 0 then
        local line = modifier .. range .. command
        reset()
        local ok, parsed = pcall(vim.api.nvim_parse_cmd, line, {})
        note('parse', line, ok, ok and vim.inspect(parsed) or parsed, state())
        reset()
        local ran, message = pcall(vim.api.nvim_exec2, line, { output = true })
        note('run', line, ran, ran and message.output or message, state())
        reset()
        vim.fn.writefile(vim.split(line, '\n'), 'lines.vim')
        local text = vim.fn.execute('source lines.vim', 'silent!')
        note('source', line, text, state())
        reset()
        text = vim.fn.execute({ 'if 0', line, 'endif' }, 'silent!')
        note('skip', line, text, state())
      end
    end
  end
end
out:close()
"""


def main() -> None:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    harness.CASES = CASES
    want, got = harness.run(Path(pinned_nvim())), harness.run(rvi)
    assert len(want) == len(got) > 9000, (len(want), len(got))
    bad = [(w[:2], g[2:], w[2:]) for g, w in zip(got, want) if g != w]
    for case, mine, theirs in bad[:8]:
        print(f"{case}\n  rvim {mine}\n  nvim {theirs}")
    if bad:
        raise SystemExit(f"FAIL: {len(bad)} of {len(want)} commands differ from nvim")
    print(f"PASS: {len(want)} commands equal nvim")


if __name__ == "__main__":
    main()
