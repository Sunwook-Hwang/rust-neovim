#!/usr/bin/env python3
"""Regex functions and searches that find many matches in one long string or line give nvim's results,
and take time that grows with the text, not with its square (#544). The match loop looks for the start
of each match a little further on; it may not measure the rest of the text every time.

Usage: python3 tests/regex_long_line_parity.py target/release/rvi
"""
from _long_line import main

MATRIX = r"""
local gap = ('.'):rep(61)
local texts = {
  ascii = 'ab (c) d; ',
  utf8 = 'bä ẞß\204\129 k\226\132\170ſS 한b ',
  gaps = 'b' .. gap .. 'k' .. gap .. '\226\132\170' .. gap .. ('x'):rep(130) .. 'äb\204\129c',
}
local patterns = {
  'b', 'b ', '\\cB', '\\ck', '\\cs', '\\Ck', 'ä', '\\cÄ', '\\cẞ', 'b\\Z', '\\Zb', 'e', '[bc]\\+', '\\(b\\)\\|c', 'b\\@<=.',
  '\\%#=1b', '\\%#=1\\cB', '\\%#=1.b', '\\%#=1\\(b\\).\\{-}\\1', '\\%#=2b\\+', 'b$', '^', '$', '\\zs', 'nothing', '\\zsb', '\\cxäb',
  '\\%#=1\\cS\\+', '\\%#=1ab *c', 'ab (c', '\\cAB (C', '\\%#=1ab (c', '\\%#=1\\cAB (C', '한', '\\c한B', '\204\129',
}
for name, text in pairs(texts) do
  for _, count in ipairs { 0, 1, 7, 40 } do
    for _, ending in ipairs { '', 'b', '\226\132\170' } do
      local subject = text:rep(count) .. ending
      line(text, count)
      vim.api.nvim_buf_set_lines(0, 0, -1, false, { subject, 'b', subject })
      for _, pattern in ipairs(patterns) do
        local row = {}
        local function add(call, ...)
          local ok, value = pcall(vim.fn[call], ...)
          table.insert(row, ok and value or tostring(value):match('E%d+.*') or 'error')
        end
        add('split', subject, pattern)
        add('split', subject, pattern, 1)
        add('substitute', subject, pattern, '<&>', 'g')
        for _, nth in ipairs { 1, 2, 9, 1000 } do
          add('matchstrpos', subject, pattern, 0, nth)
          add('matchlist', subject, pattern, 3, nth)
        end
        add('match', subject, pattern, #subject)
        add('match', subject, pattern, #subject + 3)
        add('matchbufline', '%', pattern, 1, '$')
        add('matchstrlist', { subject, '', subject }, pattern)
        vim.fn.cursor(1, 1)
        for _ = 1, 5 do add('searchpos', pattern, 'W') end
        vim.fn.cursor(3, 9999999)
        for _ = 1, 5 do add('searchpos', pattern, 'bW') end
        pcall(vim.cmd, 'silent! %s/' .. pattern .. '/[&]/g')
        table.insert(row, lines())
        vim.cmd('silent! undo')
        vim.api.nvim_buf_set_lines(0, 0, -1, false, { subject, 'b', subject })
        result[('%s x%d+%s %s'):format(name, count, ending, pattern)] = count < 2 and row or digest(row)
      end
    end
  end
end
"""

TEXT = "local text = ('ab (c) d; '):rep(count) "
LINE = "line('ab (c) d; ', count) "

COMMANDS = {
    "split()": TEXT + "vim.fn.split(text, 'b')",
    "substitute()": TEXT + "vim.fn.substitute(text, 'b', 'x', 'g')",
    "substitute() \\c": TEXT + "vim.fn.substitute(text, [[\\cB]], 'x', 'g')",
    "substitute() of a class": TEXT + "vim.fn.substitute(text, [[[bc]\\+]], 'x', 'g')",
    "substitute() with the old engine": TEXT + "vim.fn.substitute(text, [[\\%#=1b\\+]], 'x', 'g')",
    "match() with a count": TEXT + "vim.fn.match(text, 'd; ab', 0, count - 2)",
    "matchbufline()": LINE + "vim.fn.matchbufline('%', 'b', 1, 1)",
    "matchstrlist()": TEXT + "vim.fn.matchstrlist({ text }, 'b')",
    "search('b$')": LINE + "vim.fn.search('b$')",
    "search('\\cb$')": LINE + "vim.fn.search([[\\cb$]])",
    "?ab": LINE + "keys('$?ab<CR>')",
    ":s///g": LINE + "vim.cmd('s/b/x/g')",
    ":s with groups": LINE + "vim.cmd([[s/\\v(a)(b)/\\2\\1/g]])",
}

if __name__ == "__main__":
    raise SystemExit(main(__doc__, MATRIX, COMMANDS))
