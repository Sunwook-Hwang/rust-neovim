#!/usr/bin/env python3
"""`g~`, `gU`, `gu`, `g?` and `~` on a long line change the same text as nvim, report the same change
to a listener, and take time that grows with the line, not with its square (#543). The Visual block
commands and `l` walked the line in the same way.

Usage: python3 tests/change_case_long_line_parity.py target/release/rvi
"""
from _long_line import main

MATRIX = r"""
local texts = {
  ascii = 'ab (c) d; ',
  utf8 = 'äÖ ßx İı e\204\129 한 ',
  overlong = 'a\193\129b\193\161\224\129\132C ',
  narrow = 'k\226\132\170ſS ',
}
local commands = {
  'g~~', 'gUU', 'guu', 'g??', '3g~~', 'v$~', 'vjU', 'Vju', '5lg~3w', '$g~b', '9999~', '7~', '$20~',
  '<C-v>j3l~', '<C-v>j$U', '<C-v>j2lg?', 'g~~u', 'gUUu<C-r>', 'g~~.', 'g~iw', 'g~G',
  '<C-v>j$Axy<Esc>', '<C-v>jlIxy<Esc>', '<C-v>j$rz', '<C-v>j3lcq<Esc>', '<C-v>j$y$p', '3<C-v>jd',
  '40lx', '$40hx', '40<Right>x',
}
for name, text in pairs(texts) do
  for _, count in ipairs { 1, 60 } do
    for _, listen in ipairs { false, true } do
      for _, command in ipairs(commands) do
        line(text, count)
        vim.fn.append(1, { text:rep(count), 'last Line' })
        vim.bo.undolevels = vim.bo.undolevels
        local events = {}
        if listen then
          vim.api.nvim_buf_attach(0, false, {
            utf_sizes = true,
            on_lines = function(_, _, _, ...) table.insert(events, { 'lines', ... }) end,
            on_bytes = function(_, _, _, ...) table.insert(events, { 'bytes', ... }) end,
          })
        end
        keys(command)
        result[('%s x%d %s %s'):format(name, count, command, listen)] = {
          count == 1 and lines() or digest(lines()), vim.fn.getpos('.'), vim.fn.getpos("'["),
          vim.fn.getpos("']"), #events, digest(events), #events < 9 and events or 0, vim.v.errmsg,
        }
      end
    end
  end
end
"""

LINE = "line('ab (c) d; ', count) "

COMMANDS = {
    "g??": LINE + "keys('g??')",
    "gUU": LINE + "keys('gUU')",
    "v$~": LINE + "keys('v$~')",
    "9999999~": LINE + "keys('9999999~')",
    "~ with a listener for UTF sizes": LINE + """
      vim.api.nvim_buf_attach(0, false, { utf_sizes = true, on_lines = function() end })
      keys('3000~')""",
    "CTRL-V $ A": LINE + "keys('<C-v>$Axx<Esc>')",
    "l": LINE + "keys('9999999l')",
    "CTRL-R CTRL-W at the end": LINE + "keys('$') for _ = 1, 3 do vim.fn.expand('<cword>') end",
}

if __name__ == "__main__":
    raise SystemExit(main(__doc__, MATRIX, COMMANDS))
