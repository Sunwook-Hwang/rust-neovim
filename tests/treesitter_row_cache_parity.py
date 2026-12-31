#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for the highlights of rows that an edit in ANOTHER row changes.

The Rust highlighter keeps what the query gave for a row. A match can reach over several rows, and
the node that decides it is often one that the query does not capture, so an edit above, inside or
below the match recolours rows whose own text is the same. Every script edits rows in place (a new
line count drops the whole cache), undoes and redoes, folds, scrolls and splits, and compares the
screen of every step with nvim: bundled queries of Lua, Vim, C and Markdown with their injections,
and queries whose matches are sequences, anchors, quantifiers, negated fields and ancestors.

usage: treesitter_row_cache_parity.py <binary>
"""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
STEPS = 150

PROBE = r"""
local api, ts = vim.api, vim.treesitter
vim.opt.rtp:append(vim.env.PARSER_RTP)
vim.o.columns, vim.o.lines, vim.o.scrolloff = 50, 26, 0
vim.o.laststatus, vim.o.foldmethod = 0, 'manual'
local out = {}

local ids = {}
local function screen()
  local rows = {}
  for row = 0, vim.o.lines - 2 do
    local cells = {}
    for col = 0, 35 do
      local cell = api.nvim__inspect_cell(1, row, col)
      local key = vim.inspect(cell[2] or {}, { newline = '', indent = '' })
      ids[key] = ids[key] or vim.fn.sha256(key):sub(1, 8)
      cells[#cells + 1] = (cell[1] or '') .. ids[key]
    end
    rows[#rows + 1] = table.concat(cells)
  end
  return vim.fn.sha256(table.concat(rows, '\n'))
end
local function parsing()
  for _, hl in pairs(ts.highlighter.active) do
    if hl.parsing then return true end
  end
  return false
end
-- Draws until no asynchronous parse is left that would draw again.
local function draw(cmd)
  vim.cmd(cmd)
  repeat
    local waited = parsing()
    vim.wait(20000, function() return not parsing() end, 1)
    vim.cmd(cmd)
  until not waited and not parsing()
end
local function keys(k)
  api.nvim_feedkeys(vim.keycode(k), 'ntx', false)
end
local function open(lines, lang)
  vim.cmd('silent! only!')
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, lines)
  api.nvim_win_set_buf(0, buf)
  ts.start(buf, lang)
  draw('redraw!')
  return buf
end
for i, name in ipairs({
  '@function.lua', '@variable.lua', '@function', '@variable', '@keyword', '@string', '@comment', '@type',
  '@constant', '@a', '@b', '@c', '@d', '@e', '@markup.heading', '@markup.strong', '@label', '@property',
}) do
  api.nvim_set_hl(0, name, { fg = 0x010101 * i, sp = i })
end

-- The reported case, without and with a full redraw, and back.
do
  local buf = open({ 'foo =', '  1', 'bar()' }, 'lua')
  local function fg() return api.nvim__inspect_cell(1, 0, 0)[2].foreground end
  local seen = { fg() }
  for _, line in ipairs({ '  function() end', '  1', '  { f = function() end }' }) do
    api.nvim_buf_set_lines(buf, 1, 2, false, { line })
    draw('redraw')
    seen[#seen + 1] = fg()
    draw('redraw!')
    seen[#seen + 1] = fg()
  end
  for _, k in ipairs({ 'u', 'u', 'u', '<C-r>' }) do
    keys(k)
    draw('redraw!')
    seen[#seen + 1] = fg()
  end
  out.reported = seen
end

local function mix(name, lang, lines, pool, seed)
  local buf = open(lines, lang)
  local function rand(n)
    seed = (seed * 1103515245 + 12345) % 2147483648
    return math.floor(seed / 65536) % n + 1
  end
  local function edit()
    local row = rand(api.nvim_buf_line_count(buf)) - 1
    api.nvim_buf_set_lines(buf, row, row + 1, false, { pool[rand(#pool)] })
  end
  local ops = {
    edit, edit, edit, edit, edit, edit,
    function() edit() edit() end,
    function() -- A few bytes inside a row.
      local row = rand(api.nvim_buf_line_count(buf)) - 1
      local len = #api.nvim_buf_get_lines(buf, row, row + 1, false)[1]
      local col = rand(len + 1) - 1
      local text = ({ '"', '(', ')', 'x', ' ', '1', '=', ']]' })[rand(8)]
      api.nvim_buf_set_text(buf, row, col, row, math.min(len, col + rand(3) - 1), { text })
    end,
    function() keys('u') end,
    function() keys('u') end,
    function() keys('<C-r>') end,
    function() keys('yyp') end,
    function() keys('dd') end,
    function() keys(rand(#lines) .. 'G') end,
    function() keys(rand(4) .. '<C-e>') end,
    function() keys(rand(4) .. '<C-y>') end,
    function() pcall(vim.cmd, 'normal! zf' .. rand(4) .. 'j') end,
    function() pcall(vim.cmd, 'normal! zE') end,
    function() vim.wo.cursorline = not vim.wo.cursorline end,
    function()
      if #api.nvim_list_wins() < 3 then vim.cmd('split') else vim.cmd('only') end
    end,
    function() vim.cmd('wincmd w') end,
  }
  local seen = {}
  for i = 1, STEPS do
    local op = rand(#ops)
    ops[op]()
    draw(rand(2) == 1 and 'redraw' or 'redraw!')
    local partial = ''
    if vim.g._ts_force_sync_parsing then
      partial = screen()
    else
      -- What nvim shows between two parts of an asynchronous parse depends on the time they take.
      ts.get_parser(buf):parse(true)
    end
    draw('redraw!')
    seen[i] = { op, partial, screen() }
  end
  out[name] = seen
end

local lua_lines, lua_pool = {}, {
  'foo =', '  function() end', '  1', 'local t = {', '  a = function()', '  end,', '}', 'x, y =', '  2,',
  'return', '--[[ TODO: a', ']]', 'local s = [[', 'vim.cmd([[', '  let b = 1', '  if b | echo "x" | endif',
  '--- @param a string', '--- more', 'function foo(', '  a, b)', 'end', 'require(', '  "x")', 'foo:bar(',
  '  "%d")', 'if a then', 'else', 'a.b.c', '  = 3', '', 'string.format("%s",', '  x)', 'goto l', '::l::',
}
for i = 1, 40 do lua_lines[i] = lua_pool[(i * 7) % #lua_pool + 1] end
for _, sync in ipairs({ true, false }) do
  vim.g._ts_force_sync_parsing = sync or nil
  local kind = sync and ' sync' or ' async'
  mix('lua' .. kind, 'lua', lua_lines, lua_pool, 7)
  mix('assignments' .. kind, 'lua', {
    'foo =', '  1', 'bar.baz =', '  function() end', 'local a, b =', '  1,', '  function() end', 'f(', '  2)',
    'vim.cmd([[', '  let b = 1', '  function! F()', '  endfunction', ']])', 't = {', '  x =', '    3,', '}',
  }, { '  1', '  function() end', '  2,', 'foo =', '  "s"', '  {', '  }', '  let c = 2', '  x = 1' }, 11)
  mix('markdown' .. kind, 'markdown', {
    '# A', '', 'some **bold', 'text** and `code', 'more`', '', '```lua', 'foo =', '  function() end', '```', '',
    '- item', '  more *x', '  y*', '', '| a | b |', '| - | - |', '| c | `d` |', '', '```c', 'int f(', ' int a);',
    '```', 'Title', '=====', '<b', '>x</b>',
  }, {
    '# B', '', '**', 'x** y', '`', '```lua', '```', '```c', '=====', '| - | - |', '- item', '  1', 'foo =', '  "x"',
    'int g;', '    code', '> quote', '~~~', '<b', '[a](',
  }, 13)
  mix('c' .. kind, 'c', {
    '#define X \\', '  1', 'int', 'f(int a)', '{', '  return', '    a;', '}', 'struct s {', '  int b;', '};', '#if A',
    'static int', '  c = 1;', '#else', '/* x', '*/', '#endif', 'char *s =', '  "a"', '  "b";',
  }, {
    'int', 'f(int a)', '{', '}', ';', '  1', 'f(', ');', '/*', '*/', '#if A', '#endif', '  "s"', 'struct s {', 'a.b',
    '  = 2;', 'typedef', '#define Y(a) \\',
  }, 17)
end

-- Matches that a node without a capture decides.
vim.g._ts_force_sync_parsing = true
for i, query in ipairs({
  '((comment) @a . (assignment_statement (variable_list) @b))',
  '((comment)+ @a (function_call) @b)',
  '(chunk (assignment_statement (variable_list) @a) (return_statement))',
  '(chunk (assignment_statement (variable_list) @a) (_)* (return_statement "return" @b))',
  '(table_constructor (field name: (identifier) @a) (field name: (identifier) @b value: (function_definition)))',
  '((identifier) @a (#has-ancestor? @a table_constructor)) ((identifier) @b (#has-parent? @b arguments))',
  '(function_call arguments: (arguments . (_) @a)) (function_call arguments: (arguments (_) @b .))',
  '((assignment_statement (variable_list (identifier) @n) (expression_list (string) @a)) (#eq? @n "foo"))',
  '(assignment_statement (variable_list . (identifier) @a . ) (expression_list (_) @b (_)))'
    .. ' (table_constructor !name (field !name value: (_) @c))',
  '(assignment_statement (variable_list) @a (expression_list [(number) (string)])) @c (ERROR) @d',
  '((identifier) @a (#eq? @a "foo")) (chunk . (_) @b) (chunk (_) @c .)',
}) do
  ts.query.set('lua', 'highlights', query)
  mix('query ' .. i, 'lua', {
    '-- a', '-- b', 'foo =', '  1', 'f(', '  foo,', '  2)', 'x = {', '  a = 1,', '  b = function() end,', '  3', '}',
    'foo =', '  "s", 4', 'g()', 'return',
  }, {
    '-- a', 'foo =', 'x =', '  1', '  "s"', 'f(', '  2)', '}', 'x = {', '  b = function() end,', 'return', 'g()', '  a = 1,',
    '', '  3,', '-- foo',
  }, 19 + i)
end
io.stdout:write('PROBE=' .. vim.json.encode(out) .. '\n')
vim.cmd('qa!')
""".replace("STEPS", str(STEPS))


def run(binary: Path) -> dict:
    with tempfile.TemporaryDirectory(prefix="ts-row-cache-") as home:
        probe = Path(home) / "probe.lua"
        probe.write_text(PROBE, encoding="utf-8")
        env = editor_env(binary, home, PARSER_RTP=str(ORACLE.parent.parent / "lib/nvim"))
        result = subprocess.run(
            [str(binary), "--clean", "--headless", "-n", "-c", f"luafile {probe}", "-c", "cquit"],
            env=env, cwd=home, capture_output=True, text=True, timeout=600,
        )
    for line in (result.stdout + result.stderr).splitlines():
        if "PROBE=" in line:
            return json.loads(line.split("PROBE=", 1)[1])
    raise SystemExit(f"{binary}: no result, exit {result.returncode}\n{result.stderr[-3000:]}")


def compare(binary: Path) -> tuple[set[tuple[str, int]], int]:
    """The steps after which the screens differ (step 0: the reported case), and the number of screens."""
    want, got = run(ORACLE), run(binary)
    differ = {("reported", 0)} if got.pop("reported") != want.pop("reported") else set()
    for name, steps in want.items():
        assert len({step[2] for step in steps}) > STEPS / 4, f"{name}: the screens hardly change"
        differ |= {(name, i + 1) for i, (a, b) in enumerate(zip(steps, got[name], strict=True)) if a != b}
    return differ, 2 * sum(map(len, want.values()))


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    differ, screens = compare(binary)
    # nvim itself does not draw the same after every run of an asynchronous parse. A stale row is there
    # in each run.
    for _ in range(3):
        if differ:
            differ &= compare(binary)[0]
    for name in sorted({name for name, _ in differ}):
        steps = sorted(step for other, step in differ if other == name)
        print(f"{name}: {len(steps)} steps differ, first {steps[0]}")
    if differ:
        raise SystemExit(f"FAIL: {len(differ)} steps differ")
    print(f"PASS: {screens} screens are those of nvim after edits in other rows")


if __name__ == "__main__":
    main()
