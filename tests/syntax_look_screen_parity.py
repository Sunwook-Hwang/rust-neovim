#!/usr/bin/env python3
"""Lines with syntax are drawn as in nvim when something else looks at the syntax meanwhile.

synID(), synstack(), synconcealed() and a redraw move the one state of the syntax. All of this can run
between two cells of a line or before its first one: 'statuscolumn' (of a wrapped line for each row),
'foldtext', 'statusline', 'winbar', callbacks of a decoration provider (on_win, on_line, on_range), a
'foldexpr'. Seeded random screens ask for columns near the one that is drawn, with one or two
windows on the buffer, with 'conceallevel', 'spell' with 'spellcapcheck', 'synmaxcol', 'nowrap' and a search.

Usage: syntax_look_screen_parity.py [rvi-binary]
"""

from __future__ import annotations

import random
import sys
from pathlib import Path

from _ui_screen import compare, report

ROOT = Path(__file__).resolve().parents[1]
SCREENS = 1500
SETUP = r"""
vim.o.termguicolors = true
vim.o.shortmess = vim.o.shortmess .. 'I'
vim.o.spelllang = 'en'
vim.cmd('syntax on')
for i, name in ipairs({ 'Comment', 'String', 'Statement', 'Number', 'Type', 'Special' }) do
  vim.api.nvim_set_hl(0, name, { fg = i * 0x203040, bg = i % 2 == 0 and i * 0x100804 or nil, underline = i == 6 })
end
local busy = false
local function look(line)
  local look = Case.look
  line = math.max(1, math.min(vim.fn.line('$'), line + look.line))
  if look.kind == 'none' or busy then return '' end
  if look.kind == 'redraw' then
    busy = true
    pcall(vim.cmd, 'redraw')
    busy = false
    return ''
  end
  local name = ''
  for _, column in ipairs(look.columns) do
    if look.kind == 'stack' then
      name = #vim.fn.synstack(line, column)
    elseif look.kind == 'concealed' then
      name = vim.fn.synconcealed(line, column)[3]
    else
      name = vim.fn.synIDattr(vim.fn.synID(line, column, look.trans), 'name')
    end
  end
  return tostring(name):sub(1, 3)
end
function At(hook, line) return Case.hook == hook and look(line) or '' end
function Fold() return 'fold ' .. At('foldtext', vim.v.foldstart) end
function Level() At('foldexpr', vim.v.lnum) return vim.v.lnum > 6 and 1 or 0 end
"""
LUA = r"""
Case = ...
local case, api = Case, vim.api
vim.cmd('silent! only! | enew! | syntax clear | nohlsearch | let @/ = ""')
api.nvim_buf_set_lines(0, 0, -1, true, case.lines)
for _, command in ipairs(case.syntax) do vim.cmd('syntax ' .. command) end
vim.cmd('setlocal ' .. case.options)
vim.o.statusline = "%f %{v:lua.At('statusline',line('.'))}"
vim.wo.winbar = case.hook == 'winbar' and "%{v:lua.At('winbar',line('.'))}" or ''
vim.wo.statuscolumn = case.hook == 'statuscolumn' and "%-4{v:lua.At('statuscolumn',v:lnum)}" or ''
vim.wo.foldtext = 'v:lua.Fold()'
if case.hook == 'foldexpr' then vim.cmd('setlocal foldmethod=expr foldexpr=v:lua.Level() foldlevel=9') end
if case.hook == 'foldtext' then vim.cmd('setlocal foldmethod=manual | 2,3fold') end
local callback = case.hook:sub(1, 3) == 'on_' and {
  [case.hook] = function(_, _, _, row) At(case.hook, case.hook == 'on_win' and 1 or row + 1) end,
} or {}
api.nvim_set_decoration_provider(api.nvim_create_namespace('looks'), callback)
if case.windows then vim.cmd(case.windows) end
api.nvim_win_set_cursor(0, { case.cursor, 0 })
if case.search then vim.fn.setreg('/', case.search) vim.o.hlsearch = true end
vim.fn.winrestview({ leftcol = case.leftcol })
vim.cmd('redraw!')
if case.change then
  api.nvim_buf_set_text(0, case.change, 0, case.change, 0, { '"' })
  vim.cmd('redraw')
end
return vim.fn.winsaveview().leftcol
"""
WORDS = ["if", "end", "word", "helo", "12", "# rest of it", '"', '"text in it"', "(", ")", "(a b c)", "|x|", "한", "é", "\t", ".", "Then", "x" * 30]
SYNTAX = [
    "match Comment /#.*/",
    "match Comment /#.*/ contains=@Spell",
    'region String start=/"/ end=/"/',
    'region String start=/"/ skip=/x/ end=/"/ oneline contains=Number',
    "region Special matchgroup=Type start=/(/ end=/)/ contains=ALL",
    "region Special start=/(/ end=/)/ transparent",
    "keyword Statement if end word",
    "match Number /[0-9]\\+/",
    "match Number /[0-9]\\+/ contained",
    "match Type /|/ conceal",
    "match Type /helo/ conceal cchar=* containedin=ALL",
    "match Statement /^word\\s/ nextgroup=Number skipwhite",
    "match Special /b/ contained",
    "spell toplevel",
]
HOOKS = ["statuscolumn"] * 5 + ["foldtext", "statusline", "winbar", "on_win", "on_line", "on_range", "on_range", "foldexpr"]


def line(rnd: random.Random) -> str:
    return " ".join(rnd.choice(WORDS) for _ in range(rnd.randint(0, 14)))


def case(seed: int) -> dict:
    rnd = random.Random(seed)
    lines = [line(rnd) for _ in range(8)]
    wrap = rnd.random() < 0.7
    options = [
        "wrap" if wrap else "nowrap",
        f"conceallevel={rnd.choice([0, 0, 1, 2])}",
        rnd.choice(["spell spellcapcheck=[.]\\\\_s\\\\+", "nospell", "nospell"]),
        f"synmaxcol={rnd.choice([3000, 3000, 9, 0])}",
        rnd.choice(["linebreak", "nolinebreak", "nolinebreak"]),
        rnd.choice(["list", "nolist", "nolist"]),
        rnd.choice(["cursorline", "nocursorline"]),
    ]
    hook = rnd.choice(HOOKS)
    # Between two cells nvim ends itself when synstack() leaves the state invalid, and after a look at
    # another line it goes on with the items of that one.
    within = hook in ("statuscolumn", "on_line", "on_range")
    stack = "id" if within or hook == "on_win" else "stack"
    return {
        "lines": lines,
        "syntax": rnd.sample(SYNTAX, rnd.randint(1, 5)),
        "options": " ".join(options),
        "hook": hook,
        "look": {
            "kind": rnd.choice(["id"] * 4 + [stack, stack, "concealed", "redraw", "none"]),
            "line": 0 if within else rnd.choice([0, 0, 1, -1, 3]),
            "columns": [rnd.choice([1, 1, 2, 5, rnd.randint(1, 60)]) for _ in range(rnd.randint(1, 2))],
            "trans": rnd.randint(0, 1),
        },
        "windows": rnd.choice([False, False, False, "split", "vsplit", "split | wincmd j"]),
        "cursor": rnd.randint(1, len(lines)),
        "search": rnd.choice([False, False, False, "or", "e"]),
        "leftcol": 0 if wrap else rnd.choice([0, 0, 7]),
        "change": rnd.choice([False, False, rnd.randrange(len(lines))]),
    }


def main() -> None:
    binary = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else ROOT / "target/release/rvi"
    cases = [case(seed) for seed in range(SCREENS)]
    report(compare(binary, (47, 17), SETUP, LUA, cases), len(cases))


if __name__ == "__main__":
    main()
