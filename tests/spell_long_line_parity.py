#!/usr/bin/env python3
"""With 'spell' on, `]s`, `[s`, `spellbadword()` and typing on a long line find the same words as nvim
and take time that grows with the line, not with its square (#545). A word is looked at up to its end;
the rest of the line may not be measured for every word or character.

Usage: python3 tests/spell_long_line_parity.py target/release/rvi
"""
from _long_line import main

MATRIX = r"""
local texts = {
  good = 'Hello world. ',
  bad = 'helo wrld. the  the 12abc 0x1f 0b101 ',
  utf8 = 'na\195\175ve caf\195\169 na\195\175v wo\204\129rld \195\132rger \237\149\156\234\184\128 ',
  camel = 'helloWorld badWrod XMLParser ',
  joined = 'hello-world don\'t can\'t it\'z e.g. ',
  long = ('a'):rep(300) .. ' ' .. ('ab\204\129'):rep(40) .. ' ',
}
vim.o.spelllang = 'en'
for name, text in pairs(texts) do
  for _, count in ipairs { 1, 12 } do
    for _, options in ipairs { '', 'camel' } do
      line(text, count)
      vim.wo.spell = true
      vim.bo.spelloptions = options
      vim.fn.append(1, { 'hello wrold', text:rep(count) })
      for _, command in ipairs { ']s', '[s', ']S', '[S', ']r' } do
        vim.fn.cursor(command:sub(1, 1) == ']' and 1 or 3, command:sub(1, 1) == ']' and 1 or 9999999)
        local row = {}
        for _ = 1, 9 do
          vim.cmd('silent! normal! ' .. command)
          table.insert(row, { vim.fn.line('.'), vim.fn.col('.') })
        end
        table.insert(row, vim.fn.spellbadword())
        result[('%s x%d %s %s'):format(name, count, options, command)] = row
      end
      local ok, word = pcall(vim.fn.spellbadword, text:rep(count))
      result[('%s x%d %s spellbadword'):format(name, count, options)] = { ok, word }
      vim.fn.cursor(1, 1)
      keys(']s')
      if name ~= 'long' then
        result[('%s x%d %s suggest'):format(name, count, options)] = vim.fn.spellsuggest(vim.fn.expand('<cword>'), 5)
      end
      keys('$awrod x<Esc>')
      result[('%s x%d %s insert'):format(name, count, options)] = { lines(), vim.fn.spellbadword() }
    end
  end
end
"""

LINE = "line('hello world ', count) vim.wo.spell = true "

COMMANDS = {
    "]s": LINE + "keys(']s')",
    "[s": LINE + "keys('$[s')",
    "]s in a line with composing characters": """
      line('hello wo\\204\\129rld ', count) vim.wo.spell = true vim.fn.spellbadword() keys('$[s')""",
    "]s with 'spelloptions' camel": LINE + "vim.bo.spelloptions = 'camel' keys(']s')",
    "spellbadword()": "vim.o.spell = true vim.fn.spellbadword(('hello world '):rep(count))",
    "$ and typing, drawn": LINE + """
      vim.wo.wrap = false
      keys('$')
      vim.cmd('redraw')
      for _ = 1, 3 do keys('ix<Esc>') vim.cmd('redraw') end""",
}

if __name__ == "__main__":
    raise SystemExit(main(__doc__, MATRIX, COMMANDS))
