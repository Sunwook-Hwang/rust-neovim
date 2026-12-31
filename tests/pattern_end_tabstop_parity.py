#!/usr/bin/env python3
# mode: headless (patterns that a delimiter ends, and the tab stop options)
"""Where a pattern ends, and what the tab stop options do, as in nvim 0.12.6.

"/" and "?" commands with an escaped delimiter, an offset and a chain of patterns after ";", with
the message that shows the pattern; :s, :g, :vimgrep, :match, :syntax, :catch, :function /pat and
tag lines with escaped, missing and multibyte delimiters; 'vartabstop' and 'varsofttabstop' with
valid and wrong values, <Tab>, <BS>, ">>" and :retab with them.

Usage: pattern_end_tabstop_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PROBE = r"""
vim.g.clipboard = { name = 'fake', copy = { ['+'] = function() end, ['*'] = function() end }, paste = { ['+'] = function() return {} end, ['*'] = function() return {} end } }
local fn, api, out = vim.fn, vim.api, {}
local function show(v)
  return (type(v) == 'string' and v or vim.inspect(v, { newline = '', indent = '' })):gsub('[%z\1-\31\127-\255]', function(c) return ('\\x%02x'):format(c:byte()) end)
end
local function note(tag, ...)
  local parts = {}
  for i = 1, select('#', ...) do parts[i] = (show((select(i, ...)))) end
  out[#out + 1] = tag .. ' = ' .. table.concat(parts, ' | ')
end
local function try(tag, f, ...)
  local ok, err = pcall(f, ...)
  note(tag, ok, ok and '' or tostring(err):gsub('^.-(E%d+:)', '%1'))
end

local function lines(t) vim.cmd('enew!') api.nvim_buf_set_lines(0, 0, -1, true, t) end
local function state(tag) note(tag, api.nvim_win_get_cursor(0), fn.getreg('/'), api.nvim_buf_get_lines(0, 0, -1, true)) end
local text = { 'one a?b', 'two a/b', 'three a?c', 'four x', 'five a?b x', 'six [/] z', 'seven' }
for _, magic in ipairs({ true, false }) do
  vim.o.magic = magic
  for _, cmd in ipairs({ '/a\\/b', '?a\\?b', '?a\\?b?e', '?a\\?b?;/x', '?a\\?b?;?a\\?c', '?a\\?b?;?a\\?c?e', '/x/;?a\\?b', '/x/;?a\\?b?s+1',
    '/x/;/zzz', '/x/;/a\\?b', '?x?;?a\\?c?;?a\\?b', '/[/]/e', '/\\v[/]/e', '/\\V[/', '//', '??', '?a\\?b?;', '/x/;y', '/a/b/c' }) do
    lines(text)
    fn.cursor(4, 1)
    fn.setreg('/', 'seven')
    try('search ' .. cmd, function() note('shown', fn.execute('normal! ' .. cmd .. '\r')) end)
    state('after')
    try('range ' .. cmd, function() note('shown', fn.execute(cmd .. '=')) end)
    try('line ' .. cmd, function() note('shown', fn.execute(cmd), fn.line('.')) end)
  end
end
vim.o.magic = true
for _, cmd in ipairs({ 's/a\\/b/X/', '%s?a\\?b?X?', '%s#a#X#|s/w/Y/', 'g/a\\/b/d', 'g?a\\?c?s//Z/', 'g/a', 's/a', 'vimgrep /a\\/b/ %', 'vimgrep /one', 'vimgrep a %',
  'match Error /a\\/b/', 'match Error /a', 'match Error /a/ x', 'match Error \233a\233', 'syntax match Foo /a\\/b/', 'syntax match Foo /a', 'syntax region Foo start=/a\\/b/ end=+c+',
  'function /^zz\\/', 'function /zz/x', 'try | throw "a/b" | catch /a\\/b/ | echo "caught" | endtry', 'try | throw "ab" | catch /ab | echo 1 | endtry',
  'try | throw "ab" | catch xabx | echo "x" | endtry' }) do
  lines(text)
  try(cmd, function() note('shown', fn.execute(cmd)) end)
  state('after')
  vim.cmd('match none')
  note('syntax', fn.execute('syntax list'))
  vim.cmd('silent! syntax clear')
end
for _, value in ipairs({ '', '0', '4', '4,8', '2,3,5', '-1', '4,,8', '4,', ',4', 'x', '4x', '10000', '9999', '4,0', '00', '4,-2', ' 4', '99999999999' }) do
  for _, name in ipairs({ 'vartabstop', 'varsofttabstop' }) do
    lines({ '\tone\ttwo', '        eight  spaces', 'none' })
    try(name .. value, vim.cmd, 'setlocal ' .. name .. '=' .. value:gsub(' ', '\\ '))
    note(value, vim.bo[name], vim.bo.tabstop, fn.indent(1), fn.virtcol({ 1, '$' }), fn.shiftwidth(), fn.shiftwidth(5))
    for _, sw in ipairs({ 0, 3 }) do
      for _, et in ipairs({ true, false }) do
        for _, sta in ipairs({ true, false }) do
          vim.bo.shiftwidth, vim.bo.expandtab, vim.o.smarttab = sw, et, sta
          for _, keys in ipairs({ 'ggI\t', 'ggA\t\tz', 'GA\t\t\8', 'G0i\t\t\8x', '2Gwi\8\8', '2G>>', '2G<<', '2GI\20', '2GI\4' }) do
            vim.cmd('silent! undo 0')
            try(keys, function() api.nvim_feedkeys(api.nvim_replace_termcodes(keys:gsub('\8', '<BS>'), true, true, true) .. '\27', 'ntx', false) end)
            state('keys')
          end
        end
      end
    end
  end
end
for _, now in ipairs({ '', '8', '4,8' }) do
  for _, arg in ipairs({ '', '4', '8', '4,8', '2,3,5', '0', '-1', 'x', '4x', '4,', '-indentonly', '-indentonly 4', '-indentonly 3,7' }) do
    for _, bang in ipairs({ '', '!' }) do
      for _, et in ipairs({ true, false }) do
        lines({ '\tone\ttwo', '        eight  spaces', '  \t mixed\t \tx', 'none', '' })
        vim.bo.vartabstop, vim.bo.expandtab = now, et
        try('retab' .. bang .. ' ' .. arg, vim.cmd, 'retab' .. bang .. ' ' .. arg)
        note('retab', now, vim.bo.vartabstop, vim.bo.tabstop, fn.virtcol({ 1, '$' }))
        state('lines')
      end
    end
  end
end
vim.o.arabicshape, vim.wo.arabic = true, true
for _, word in ipairs({ '\u{644}\u{627}', '\u{628}\u{644}\u{622}', '\u{644}\u{627}\u{628}', '\u{628}\u{62a}\u{62b}', '\u{621}\u{627}', '\u{628}\u{651}\u{644}' }) do
  lines({ word .. ' x' })
  vim.wo.rightleft = false
  vim.cmd('redraw')
  local row = {}
  for col = 1, 8 do row[col] = fn.screenstring(1, col) end
  note(word, row)
end
note('done', #out)
local file = assert(io.open(vim.g.result, 'w'))
file:write(table.concat(out, '\n'))
file:close()
vim.cmd('qa!')
"""


def rows(binary: Path, directory: Path, tag: str) -> list[str]:
    home = directory / tag
    home.mkdir()
    script, result = home / "probe.lua", home / "rows"
    script.write_text(PROBE)
    run = subprocess.run(
        [binary, "--clean", "--headless", "--cmd", f"let g:result = '{result}'", "-S", script, "-c", "qa!"],
        cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL, capture_output=True, timeout=170, check=False,
    )
    if not result.exists():
        raise SystemExit(f"FAIL: {tag} wrote no rows: {run.returncode} {run.stderr[-900:]!r}")
    return result.read_text(errors="surrogateescape").replace(str(home), "HOME").split("\n")


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="pattern-end-") as directory:
        expected = rows(ORACLE, Path(directory), "nvim")
        actual = rows(binary, Path(directory), "rvi")
    different = [(a, b) for a, b in zip(expected, actual) if a != b]
    for want, got in different[:12]:
        at = next((i for i, (x, y) in enumerate(zip(want, got)) if x != y), min(len(want), len(got)))
        start = max(0, at - 60)
        print(f"{want[:40]!r} at {at}\n  nvim {want[start:at + 100]!r}\n  rvi  {got[start:at + 100]!r}")
    if different or len(expected) != len(actual):
        print(f"FAIL: {len(different)} of {len(expected)} rows differ ({len(actual)} rows from rvi)")
        return 1
    print(f"pattern end and tab stop parity: PASS ({len(expected)} rows)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
