#!/usr/bin/env python3
"""What the `:syntax` commands set for a buffer or for a window with `:ownsyntax` is as in nvim.

rvim keeps it in a record of its own, found by the block of the buffer or window. So a block that is
made at the place of one that is gone has to start from nothing, and a window with its own block must
not change the one of its buffer.

A `:syntax` command drops the states stored for the lines, but not the one of the line that was looked at
last (#780): what is asked right of that place without a redraw between still has the old stack, and the
next line goes on from it. It names patterns by their place, so it must not be asked for one of a block that is
gone.
Usage: syntax_block_state_parity.py [rvim-binary]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
set nomore noswapfile hidden lines=20 columns=60
let s:out = []
func Row(name)
  let row = [a:name]
  for l in range(1, line('$'))
    call add(row, join(map(range(1, col([l, '$'])), 'synID(l, v:val, 0) == 0 ? "-" : synIDattr(synID(l, v:val, 0), "name")[0]'), ''))
  endfor
  for what in ['', 'iskeyword', 'case', 'conceal', 'spell', 'foldlevel', 'sync']
    try
      call add(row, execute('syntax ' .. what))
    catch
      call add(row, v:exception)
    endtry
  endfor
  call add(row, [&l:isk, get(b:, 'current_syntax', 'none'), get(w:, 'current_syntax', 'none'), &l:spell])
  call add(row, map(range(1, line('$')), 'foldlevel(v:val)'))
  call add(row, map(synstack(2, 4), 'synIDattr(v:val, "name")'))
  call add(s:out, row)
endfunc
func Text()
  call setline(1, ['if foo-bar fi é été 한글 IF', 'x { if { a } } y', '/* one', 'two */ if', "a\\", 'b if'])
endfunc
func Rules()
  syn keyword Kword if été 한글 foo-bar
  syn region Region start=/{/ end=/}/ contains=Region,@Spell fold
  syn region Comm start=+/\*+ end=+\*/+ fold
  syn match Match /\<a\>/ containedin=Region
  syn cluster Spell add=Comm
endfunc
call Text()
call Row('nothing set')
call Rules()
call Row('rules')
setl foldmethod=syntax
call Row('folds')
syn iskeyword @,48-57,192-255,-
call Row('iskeyword')
syn case ignore
syn keyword Kother FI
syn conceal on
syn spell notoplevel
syn foldlevel minimum
syn sync minlines=7 maxlines=30 linebreaks=2 ccomment Comm
syn sync linecont /\\$/
call Row('switches')
syn iskeyword clear
call Row('iskeyword clear')
syn clear Kword
call Row('one group cleared')
let b:current_syntax = 'mine'
split
setl spell
ownsyntax
call Row('own block')
syn keyword Kown x y
syn iskeyword a-z
call Row('own block with rules')
wincmd p
call Row('block of the buffer')
wincmd p
close
split
ownsyntax
call Row('own block again')
close
syn sync clear
call Row('sync clear')
edit! other
call Text()
call Row('other buffer')
call Rules()
bwipe! 1
for s:i in range(5)
  enew
  call Text()
  call Row('new buffer ' .. s:i)
  call Rules()
  syn iskeyword a-z
  syn case ignore
  syn sync fromstart
  call Row('new buffer with rules ' .. s:i)
  exe 'bwipe!' bufnr()
endfor
call Text()
call Rules()
syn clear
call Row('clear')
for s:bad in ['iskeyword', 'iskeyword clearly', 'iskeyword  @,,,', 'case', 'case x', 'conceal x', 'spell x', 'foldlevel x', 'foldlevel start x', 'sync x', 'sync minlines=x']
  try
    call add(s:out, [s:bad, execute('syntax ' .. s:bad), execute('syntax iskeyword')])
  catch
    call add(s:out, [s:bad, v:exception])
  endtry
endfor
call Rules()
exe "normal! \<C-L>"
redraw!
call Row('after CTRL-L')
call add(s:out, [execute('hi Kword'), execute('hi Match'), getcompletion('Kw', 'highlight'), synIDattr(hlID('kWORD'), 'name'), synIDattr(9999, 'name')])
call matchadd('Region', 'if')
call add(s:out, map(getmatches(), 'v:val.group'))
sign define S text=x texthl=Comm linehl=Match
call add(s:out, sign_getdefined('S'))
call writefile(map(s:out, 'json_encode(v:val)'), 'out')
qa!
"""

# Each command between two looks at the syntax, the second one left of, at and right of the first, and on
# the next line.
LOOKS = r"""
vim.o.swapfile, vim.o.hidden, vim.o.columns, vim.o.lines = false, true, 70, 20
local fn, cmd = vim.fn, vim.cmd
local text = { ' abc "def ghi wrngq" foo (bar wrngq baz', 'still) wrngq "x y" end foo { wrngq', 'last } foo wrngq abc "un', 'closed" zed' }
local rules = {
  { 'region Str start=/"/ end=/"/', 'match Mat /abc/', 'keyword Key foo', 'match Last /zzz/' },
  { 'region Str start=/"/ end=/"/ contains=@Spell concealends', 'region Par matchgroup=Mg start=/(/ end=/)/ conceal cchar=* contains=@NoSpell,Str',
    'match Next /still/ nextgroup=Then skipwhite', 'match Then /wrngq/ contained transparent', 'keyword Key end conceal', 'cluster Clu contains=Str', 'match Last /zzz/' },
  { 'sync match Sync /zzz/', 'match Mat /b\\w\\+/ contained', 'region Par start=/(/ end=/)/ contains=Mat,Key', 'keyword Key foo wrngq',
    'region Bra matchgroup=Mg start=/{/ end=/}/ keepend', 'spell toplevel', 'sync minlines=1' },
}
local commands = {
  'syn match New /wrngg/', 'syn match New /wrngq/ containedin=ALL', 'syn region New start=/ghi/ end=/still/', 'syn keyword New zzz',
  'syn keyword New bar wrngq containedin=Par contained', 'syn cluster Spell add=New', 'syn cluster Clu add=Key', 'syn iskeyword a-f',
  'syn spell notoplevel', 'syn case ignore', 'syn conceal on', 'syn foldlevel minimum', 'syn sync fromstart', 'syn sync clear',
  'syn sync match Sync grouphere NONE /foo/', 'syn clear Key', 'syn clear Last', 'syn clear @Spell', 'syn clear', 'syn reset', 'syn list',
  'syn match', 'ownsyntax none', 'noautocmd ownsyntax none', 'split | wincmd p', 'edit! | syn match New /bar/',
}
local look = {
  id = function(l, c) return fn.synID(l, c, 0) .. '~' .. fn.synID(l, c, 1) end,
  stack = function(l, c) return table.concat(fn.synstack(l, c), '/') end,
  conceal = function(l, c) return table.concat(fn.synconcealed(l, c), '~') end,
  spell = function(l, c) fn.cursor(l, c) cmd 'silent! normal! ]s' return fn.line '.' .. '~' .. fn.col '.' end,
  redraw = function() cmd 'redraw!' return '' end,
}
local out = {}
for i, set in ipairs(rules) do
  for _, command in ipairs(commands) do
    for _, first in ipairs { 'id', 'stack', 'spell', 'redraw' } do
      for _, at in ipairs { { 1, 3 }, { 1, 25 }, { 2, 14 } } do
        local row = { i, command, first, at[1], at[2], ':' }
        for _, second in ipairs { 'id', 'stack', 'conceal', 'spell' } do
          for _, to in ipairs { { at[1], at[2] - 2 }, at, { at[1], at[2] + 9 }, { at[1] + 1, 2 } } do
            cmd 'silent! only! | enew! | setl nospell | syn clear | syn sync clear'
            vim.api.nvim_buf_set_lines(0, 0, -1, false, text)
            for _, rule in ipairs(set) do cmd('syn ' .. rule) end
            vim.wo.spell = true
            row[#row + 1] = look[first](at[1], at[2])
            pcall(cmd, 'silent ' .. command)
            vim.wo.spell = true
            row[#row + 1] = look[second](to[1], to[2])
            row[#row + 1] = look.stack(to[1], to[2] + 4) .. ' ' .. look.stack(to[1] + 1, 3) .. ';'
          end
        end
        out[#out + 1] = table.concat(row, ' ')
      end
    end
  end
end
fn.writefile(out, 'out')
cmd 'qa!'
"""

# The buffer, the window or the block of the line that was looked at goes away before the second look, also while
# an autocommand or 'foldexpr' looks.
LIFE = r"""
vim.o.swapfile, vim.o.hidden, vim.o.columns, vim.o.lines = false, true, 70, 20
local fn, cmd, api = vim.fn, vim.cmd, vim.api
local function name(id) return fn.synIDattr(id, 'name') end
local function stack(l, c) return table.concat(vim.tbl_map(name, fn.synstack(l, c)), '/') end
local text = { ' abc "def ghi wrngq" foo (bar wrngq baz', 'still) wrngq "x y" end foo { wrngq', 'last } foo wrngq abc "un' }
local rules = { 'cluster Clu contains=Key', 'match Mat /abc/', 'region Str start=/"/ end=/"/ contains=@Spell,Key', 'keyword Key foo ghi',
  'region Par matchgroup=Mg start=/(/ skip=/\\\\)/ end=/)/ contains=@Clu,Mat fold', 'sync minlines=1' }
local function fill() api.nvim_buf_set_lines(0, 0, -1, false, text) end
local function define() for _, rule in ipairs(rules) do cmd('silent! syn ' .. rule) end end
local function ends(c) return function() cmd('silent! ' .. c) end end
local first = {
  id = function() fn.synID(1, 30, 1) end,
  spell = function() fn.cursor(1, 28) cmd 'silent! normal! ]s' end,
}
local ways = {
  { 'bwipe', ends 'bwipe!' }, { 'bdelete', ends 'bdelete!' }, { 'enew, bwipe', ends 'enew! | bwipe! #' }, { 'wiped twice', ends 'bwipe! | bwipe!' },
  { 'own twice', ends 'ownsyntax a | ownsyntax b' }, { 'own, no autocommand, twice', ends 'noautocmd ownsyntax a | noautocmd ownsyntax b' },
  { 'own, enew, own', ends 'noautocmd ownsyntax a | enew! | noautocmd ownsyntax b' },
  { 'own, defined, own', function() cmd 'noautocmd ownsyntax a' define() fn.synID(1, 30, 1) cmd 'noautocmd ownsyntax b' end },
  { 'own, defined, clear', function() cmd 'noautocmd ownsyntax a' define() fn.synID(1, 30, 1) cmd 'syn clear' end },
  { 'own window closed', function() cmd 'split | noautocmd ownsyntax a' define() fn.synID(1, 30, 1) cmd 'close' end },
  { 'own window only', function() cmd 'split | noautocmd ownsyntax a' define() fn.synID(1, 30, 1) cmd 'wincmd p | only!' end },
  { 'own, other file', function() cmd 'noautocmd ownsyntax a' define() fn.synID(1, 30, 1) cmd 'edit! other' end },
  { 'own, split shares', function() cmd 'noautocmd ownsyntax a' define() fn.synID(1, 30, 1) cmd 'split' end },
  { 'reset', ends 'syntax reset' }, { 'off', ends 'syntax off' }, { 'on', ends 'syntax on' }, { 'off, on', ends 'syntax off | syntax on' },
  { 'enable', ends 'syntax enable' }, { 'set syntax=', ends 'set syntax=' }, { 'set syntax=c', ends 'set syntax=c' }, { 'set filetype', ends 'set ft=lua' },
  { 'edit!', ends 'edit!' }, { 'edit other', ends 'edit! other' }, { 'file, edit!', function() cmd('silent! file name' .. fn.bufnr() .. ' | edit!') end }, { 'enew', ends 'enew!' },
  { 'clear', ends 'syn clear' }, { 'clear, one new', ends 'syn clear | syn match New /b/' }, 
 { 'clear @Clu', ends 'syn clear @Clu' }, { 'delete lines', ends '%d' },
  { 'split, bwipe', ends 'split | bwipe!' }, { 'tab', ends 'tab split | tabclose' }, { 'bunload', ends 'bunload!' },
}
-- nvim reads freed or unset memory for these, and ends at times.
if vim.env.FREED then
  vim.list_extend(ways, {
    { 'own, buffer wiped', function() cmd 'noautocmd ownsyntax a' define() fn.synID(1, 30, 1) cmd 'bwipe!' end },
    { 'clear Str Par', ends 'syn clear Str Par' }, { 'clear Str Par, clear', ends 'syn clear Str Par | syn clear' },
  })
end
local events = { none = false, Syntax = 'Syntax', BufUnload = 'BufUnload', BufWipeout = 'BufWipeout', BufWinLeave = 'BufWinLeave', foldexpr = false }
local second = {
  id = function(l, c) return name(fn.synID(l, c, 0)) .. '~' .. name(fn.synID(l, c, 1)) end,
  stack = stack,
  spell = function(l, c) fn.cursor(l, c) cmd 'silent! normal! ]s' return fn.line '.' .. '~' .. fn.col '.' end,
  redraw = function() cmd 'redraw!' local o = {} for c = 1, 40 do o[c] = fn.screenattr(1, c) end return table.concat(o, ' ') end,
}
local names = { 'id', 'spell' }
local seconds = { 'id', 'stack', 'spell', 'redraw' }
local places = { { 1, 30 }, { 1, 37 }, { 2, 3 } }
local heard
function _G.Look() heard[#heard + 1] = stack(1, 34) .. '=' .. name(fn.synID(1, 36, 1)) .. '=' .. name(fn.synID(1, 5, 0)) end
function _G.Fold() return fn.synID(vim.v.lnum, 12, 1) > 0 and #fn.synstack(1, 33) or 0 end
local out = {}
for _, event in ipairs { 'none', 'Syntax', 'BufUnload', 'BufWipeout', 'BufWinLeave', 'foldexpr' } do
  for _, way in ipairs(ways) do
    for _, one in ipairs(names) do
      for _, two in ipairs(seconds) do
        for _, at in ipairs(places) do
          if not (two == 'redraw' and at ~= places[2]) and (event == 'none' or one == 'id' and two ~= 'stack' and two ~= 'spell') then
            local row = table.concat({ event, way[1], one, two, at[1], at[2] }, ', ')
            cmd 'silent! only! | enew! | setl nospell foldmethod=manual ft= syntax= | syn clear | syn sync clear'
            fill() define() vim.wo.spell = true heard = {}
            if events[event] then cmd('augroup Look | au! | au ' .. event .. ' * lua Look() | augroup END') end
            if event == 'foldexpr' then vim.wo.foldexpr = 'v:lua.Fold()' vim.wo.foldmethod = 'expr' vim.wo.foldlevel = 9 end
            first[one]()
            local ok, e = pcall(way[2])
            if events[event] then cmd 'augroup Look | au! | augroup END' end
            if not vim.bo.modifiable then vim.bo.modifiable = true end
            if api.nvim_buf_line_count(0) < 3 then fill() end
            vim.wo.spell = true
            local good, answer = pcall(second[two], at[1], at[2])
            out[#out + 1] = table.concat({ row, tostring(ok), table.concat(heard, ' '), tostring(answer), stack(1, 38), stack(2, 4) }, ' ; ')
          end
        end
      end
    end
  end
end
fn.writefile(out, 'out')
cmd 'qa!'
"""


def run(binary: Path, script: str, name: str, **more: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        (Path(tmp) / name).write_text(script)
        env = editor_env(binary, XDG_STATE_HOME=tmp, XDG_DATA_HOME=tmp, XDG_CONFIG_HOME=tmp, NVIM_LOG_FILE=f"{tmp}/log", **more)
        done = subprocess.run(
            [str(binary), "-n", "-i", "NONE", "--clean", "--headless", "-S", name],
            env=env, cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=180,
        )  # fmt: skip
        out = Path(tmp) / "out"
        if not out.exists():
            return [f"no output, exit {done.returncode}: {done.stderr[-2000:]}"]
        return out.read_text().splitlines()


def main() -> int:
    root = Path(__file__).resolve().parents[1]
    # The editor starts in another directory, so a relative path would not lead to it.
    rvim = Path(sys.argv[1] if len(sys.argv) > 1 else root / "build/reovim/bin/nvim").resolve()
    want, got = (
        run(editor, SCRIPT, "s.vim") + run(editor, LOOKS, "looks.lua") + run(editor, LIFE, "life.lua")
        for editor in (Path(oracle_path()), rvim)
    )
    if len(run(rvim, LIFE, "life.lua", FREED="1")) < 1190:
        print("FAIL: rvim ended where nvim reads memory that is free")
        return 1
    if len(want) < 2000:
        print("FAIL: the script did not run in nvim:", want[-1])
        return 1
    bad = [(a, b) for a, b in zip(want, got) if a != b]
    for a, b in bad[:5]:
        print(f"FAIL\n  nvim: {a}\n  rvim: {b}")
    if len(want) != len(got):
        print(f"FAIL: {len(want)} rows in nvim, {len(got)} in rvim: {got[-1]}")
    if bad or len(want) != len(got):
        return 1
    print(f"PASS: {len(want)} states of the syntax are as in nvim")
    return 0


if __name__ == "__main__":
    sys.exit(main())
