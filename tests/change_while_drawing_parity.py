#!/usr/bin/env python3
"""Code of the user that runs while a window is drawn or measured, and that changes the window.

A decoration provider, 'statuscolumn', 'foldexpr', 'foldtext', a status line or a window bar sets an
option, makes or opens a fold, moves the cursor or the topline, resizes a window or sets an extmark.
What was looked up before it ran does not hold behind it. The screen, the view of all windows, the
heights of the text and the number of the calls are those of nvim.

A run takes a sample and the rows of ALWAYS; `--part 0/1` takes all 1.1 million cases, `--only`
those with this text in their name.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

# Rows that were wrong once.
ALWAYS = [
    "cole2 | conceal | fold wrapped cole0 | first | w$",
    "cole2 | conceal | fold wrapped cole0 | first | L",
    "cole2 | conceal | fold wrapped cole0 | each | redraw",
    "cole2 | on_line | height | line 5 | redraw",
    "cole2 | on_line | height | line 5 | stl",
    "nested open | on_range | height | line 5 | folds",
    "cole2 | conceal | close folds | third | zz",
    "cole2 | conceal | close folds | third | C-b",
    "nowrap number | conceal | topfill | first | screenpos",
    "cole2 | on_line | stc | each | 9j",
    "plain | on_range | stc | each | redraw!",
]
# nvim reads what it has freed when the marks that it walks over are set again, and it draws a column
# that is wider than the screen behind the end of its line: it crashes or shows any number. There the
# editor under test has to come through, no more.
FREED = re.compile(r" \| (conceal|statuscolumn) \| virt_lines| \| statuscolumn \| virt inline| \| (on_line|on_range|conceal|statuscolumn) \| stc \| ")

SCRIPT = r"""
local fn, api, cmd = vim.fn, vim.api, vim.cmd
local START = tonumber(vim.env.START or 0)
local F = assert(io.open(vim.env.OUT, 'a')) F:setvbuf('line')
local part, parts = tonumber(vim.env.PART), tonumber(vim.env.PARTS)
local always = {}
for name in (vim.env.ALWAYS or ''):gmatch('[^\n]+') do always[name] = true end
local function show(v) return fn.strtrans((vim.inspect(v, { newline = ' ', indent = '' }):gsub('0x%x+', 'PTR'))) end
local ns, ms = api.nvim_create_namespace('p'), api.nvim_create_namespace('m')
local fired, hook, when, change, main, busy, log = 0, nil, nil, nil, nil, false, {}
function _G.Hit(name, line)
  if name ~= hook or busy then return end
  fired = fired + 1
  if when == 'first' and fired > 1 or when == 'line 5' and line ~= 5 or when == 'third' and fired ~= 3 or fired > 200 then return end
  busy = true
  local ok, err = pcall(change)
  busy = false
  if not ok and #log < 3 then log[#log + 1] = (tostring(err):match('E%d+.*') or tostring(err):gsub('^.-lua:%d+: ', '')):sub(1, 90) end
end
function _G.Expr(name, value) _G.Hit(name, vim.v.lnum) return value end
api.nvim_set_decoration_provider(ns, {
  on_start = function() Hit('on_start') end, on_buf = function() Hit('on_buf') end,
  on_win = function(_, w) Hit('on_win') end,
  on_line = function(_, w, b, row) Hit('on_line', row + 1) end,
  on_range = function(_, w, b, row) Hit('on_range', row + 1) end,
  on_end = function() Hit('on_end') end,
  _on_conceal_line = function(_, w, b, row) Hit('conceal', row + 1) if _G.Hide and row % 7 == 3 then return true end end,
  _on_spell_nav = function() Hit('spell_nav') end, _on_hl_def = function() Hit('hl_def') end,
})
local text = { 'line 1', ('LONG_LINE_WRAPS_ '):rep(6), 'line 3 mispeled', '\tline 4 (x', 'line 5', ('한글'):rep(20), 'line 7', '', 'line 9 http', 'line 10)' }
for i = 11, 40 do text[i] = i % 6 == 0 and ('word' .. i .. ' '):rep(12) or ('  '):rep(i % 3) .. 'line ' .. i end
local hooks = { 'on_start', 'on_buf', 'on_win', 'on_line', 'on_range', 'on_end', 'conceal', 'spell_nav', 'hl_def', 'statuscolumn', 'foldexpr', 'foldtext', 'statusline', 'winbar', 'tabline', 'ruler' }
local function setl(name, value) return function() api.nvim_set_option_value(name, value, { win = main, scope = 'local' }) end end
local function setb(name, value) return function() api.nvim_set_option_value(name, value, { buf = api.nvim_win_get_buf(main) }) end end
local function inwin(c) return function() api.nvim_win_call(main, function() cmd(c) end) end end
local function mark(row, opts) return function() api.nvim_buf_set_extmark(api.nvim_win_get_buf(main), ms, row, 0, vim.tbl_extend('force', { id = 7 }, opts)) end end
local changes = {
  { 'none', function() end },
  { 'fold wrapped', inwin('2,9fold') }, { 'fold wrapped cole0', inwin('silent! 2,9fold | setl cole=0') }, { 'fold wrapped cole2', inwin('silent! 2,9fold | setl cole=2') },
  { 'fold later', inwin('silent! 12,20fold') }, { 'open folds', inwin('normal! zR') }, { 'close folds', inwin('normal! zM') }, { 'del folds', inwin('normal! zE') }, { 'fdl', setl('foldlevel', 0) }, { 'nofen', setl('foldenable', false) }, { 'fdm marker', setl('foldmethod', 'marker') }, { 'fdm indent', setl('foldmethod', 'indent') }, { 'fdm manual', setl('foldmethod', 'manual') },
  { 'cole0', setl('conceallevel', 0) }, { 'cole2', setl('conceallevel', 2) }, { 'cole3', setl('conceallevel', 3) }, { 'cocu', setl('concealcursor', 'nvic') },
  { 'nowrap', setl('wrap', false) }, { 'wrap', setl('wrap', true) }, { 'nu', setl('number', true) }, { 'rnu', setl('relativenumber', true) }, { 'nuw', setl('numberwidth', 9) }, { 'fdc', setl('foldcolumn', '4') }, { 'scl', setl('signcolumn', 'yes:3') }, { 'noscl', setl('signcolumn', 'no') },
  { 'list', setl('list', true) }, { 'lcs', setl('listchars', 'eol:$,tab:>-,extends:X,precedes:Y') }, { 'fcs', setl('fillchars', 'fold:=,eob:@') }, { 'sbr', setl('showbreak', '>>>>') }, { 'lbr', setl('linebreak', true) }, { 'bri', setl('breakindent', true) }, { 'briopt', function() setl('breakindentopt', 'sbr,shift:8')() setl('breakindent', true)() end },
  { 'cul', setl('cursorline', true) }, { 'cuc', setl('cursorcolumn', true) }, { 'cc', setl('colorcolumn', '3,9') }, { 'culopt', setl('cursorlineopt', 'screenline') }, { 'spell', setl('spell', true) }, { 'nospell', setl('spell', false) }, { 'so', setl('scrolloff', 5) }, { 'sms', setl('smoothscroll', true) }, { 'winhl', setl('winhighlight', 'Normal:Error') }, { 'winbl', setl('winblend', 30) }, { 'rl', setl('rightleft', true) }, { 'diff', setl('diff', true) }, { 'stc', setl('statuscolumn', '%l|') }, { 'nostc', setl('statuscolumn', '') }, { 'wbr', setl('winbar', 'BAR') }, { 'nowbr', setl('winbar', '') }, { 'fde', setl('foldexpr', '1') }, { 'fdt', setl('foldtext', '"new"') }, { 'fdt empty', setl('foldtext', '') },
  { 'ts', setb('tabstop', 3) }, { 'syn', setb('syntax', 'vim') }, { 'mps', setb('matchpairs', '<:>') }, { 'isk', setb('iskeyword', '@') },
  { 'conceal_lines', mark(4, { conceal_lines = '', end_row = 5 }) }, { 'virt_lines', mark(4, { virt_lines = { { { 'V1' } }, { { 'V2' } } } }) }, { 'virt_lines above', mark(0, { virt_lines = { { { 'V1' } } }, virt_lines_above = true }) }, { 'virt inline', mark(4, { virt_text = { { ('I'):rep(30) } }, virt_text_pos = 'inline' }) }, { 'virt eol', mark(4, { virt_text = { { 'E' } } }) }, { 'virt overlay', mark(4, { virt_text = { { 'OO' } }, virt_text_pos = 'overlay' }) }, { 'sign', mark(4, { sign_text = 'S>' }) }, { 'hl line', mark(4, { line_hl_group = 'Error' }) }, { 'hl range', mark(1, { end_row = 6, hl_group = 'Search', hl_eol = true }) }, { 'conceal', mark(1, { end_col = 40, conceal = '' }) }, { 'ephemeral', mark(4, { virt_text = { { 'P' } }, ephemeral = true }) }, { 'nl hl', mark(4, { number_hl_group = 'Error' }) },
  { 'marks gone', function() api.nvim_buf_clear_namespace(api.nvim_win_get_buf(main), ms, 0, -1) end },
  { 'cursor', function() api.nvim_win_set_cursor(main, { 6, 3 }) end }, { 'cursor far', function() api.nvim_win_set_cursor(main, { 35, 0 }) end }, { 'topline', inwin('call winrestview({"topline": 5})') }, { 'topfill', inwin('call winrestview({"topline": 5, "topfill": 1})') }, { 'skipcol', inwin('call winrestview({"skipcol": 10})') }, { 'leftcol', inwin('call winrestview({"leftcol": 3})') }, { 'zt', inwin('normal! 9Gzt') }, { 'C-e', inwin('exe "normal! \\<C-e>"') },
  { 'height', function() api.nvim_win_set_height(main, 5) end }, { 'width', function() api.nvim_win_set_width(main, 15) end }, { 'text', function() api.nvim_buf_set_lines(api.nvim_win_get_buf(main), 1, 3, true, { 'NEW' }) end }, { 'less text', function() api.nvim_buf_set_lines(api.nvim_win_get_buf(main), 4, -1, true, {}) end }, { 'split', function() cmd('split') end }, { 'match', inwin('call matchadd("Search", "line")') }, { 'hls', function() cmd('let @/ = "line" | set hlsearch') end }, { 'hi', function() cmd('hi Normal ctermfg=3') end }, { 'redraw', function() cmd('redraw') end }, { 'wmem', function() fn.line('w$') fn.virtcol('$') api.nvim_win_text_height(main, {}) end }, { 'foldclosed', function() api.nvim_win_call(main, function() fn.foldclosed(5) fn.foldlevel(20) end) end }, { 'undolevels', function() cmd('silent! normal! x') end }, { 'dsp', function() cmd('set display=uhex') end }, { 'ambw', function() cmd('set ambiwidth=double') end }, { 'ls0', function() cmd('set laststatus=0') end }, { 'ch3', function() cmd('set cmdheight=3') end }, { 'stal2', function() cmd('set showtabline=2') end }, { 'columns', function() cmd('set columns=30') end }, { 'lines', function() cmd('set lines=9') end },
}
local setups = {
  { 'cole2', 'setl cole=2' }, { 'plain', '' }, { 'fold closed', 'setl cole=2 fdm=manual | 2,4fold | 6,7fold' }, { 'nested open', 'setl fdm=manual | 2,20fold | 5,9fold | normal! zR' }, { 'expr', 'setl cole=2 fdm=expr fdl=0 | normal! 1G' },
  { 'marks', 'lua M()' }, { 'two windows', 'split | wincmd p | setl cole=2' }, { 'scrolled', 'setl cole=2 | normal! 20Gzt' }, { 'hidden rows', 'lua _G.Hide = true vim.wo.conceallevel = 2' }, { 'nowrap number', 'setl nowrap nu cole=3' },
}
function _G.M() for i, o in ipairs({ { virt_lines = { { { 'vl' } } } }, { sign_text = 's' }, { virt_text = { { 'in' } }, virt_text_pos = 'inline' }, { conceal_lines = '' } }) do api.nvim_buf_set_extmark(0, ms, i * 3, 0, o) end vim.wo.cole = 2 end
local function reset()
  hook = nil Hide = false
  cmd('silent! tabonly | silent! only! | silent! %bwipe!')
  cmd('set all& nofsync noswapfile hidden nomore columns=20 lines=14 shada= shm+=I sidescroll=1 noequalalways redrawtime=100000 | set laststatus=0 showtabline=0 cmdheight=2 | set laststatus=2 showtabline=1 cmdheight=1 | hi clear | let @/ = ""')
  api.nvim_buf_set_lines(0, 0, -1, true, text) vim.bo.modified = false cmd('normal! gg')
  main = api.nvim_get_current_win()
end
local function install(h)
  if h == 'statuscolumn' then vim.wo.statuscolumn = '%{v:lua.Expr("statuscolumn","")}%l ' end
  if h == 'foldexpr' then vim.wo.foldexpr = 'v:lua.Expr("foldexpr",v:lnum%7==2?">1":"=")' vim.wo.foldmethod = 'expr' vim.wo.foldlevel = 0 elseif vim.wo.foldmethod == 'expr' then vim.wo.foldexpr = 'v:lnum%7==2?">1":"="' end
  if h == 'foldtext' then vim.wo.foldtext = 'v:lua.Expr("foldtext","FT")' if fn.foldclosed(2) < 0 and vim.wo.foldmethod == 'manual' then cmd('silent! 2,4fold') end end
  if h == 'statusline' then vim.wo.statusline = '%{v:lua.Expr("statusline","S")}%l,%c %P' vim.o.laststatus = 2 end
  if h == 'winbar' then vim.wo.winbar = '%{v:lua.Expr("winbar","W")}%l' end
  if h == 'tabline' then vim.o.tabline = '%{v:lua.Expr("tabline","T")}' vim.o.showtabline = 2 end
  if h == 'ruler' then vim.o.laststatus = 0 vim.o.ruler = true vim.o.rulerformat = '%{v:lua.Expr("ruler","R")}%l' end
end
local function screen()
  local t = {} for r = 1, vim.o.lines do local s = {} for c = 1, vim.o.columns do s[c] = fn.screenstring(r, c) end t[r] = table.concat(s):gsub('%s+$', '') end return t
end
local function info()
  local v = {}
  for _, w in ipairs(api.nvim_list_wins()) do v[#v + 1] = api.nvim_win_call(w, function() local s = fn.winsaveview() return { fn.line('w0'), fn.line('w$'), s.topline, s.lnum, s.col, s.leftcol, s.skipcol, s.topfill, fn.winheight(0), fn.winwidth(0), fn.winline(), fn.wincol(), fn.foldclosed(5), fn.foldclosedend(13) } end) end
  return v
end
local looks = {
  { 'redraw', function() cmd('redraw') return info() end }, { 'redraw!', function() cmd('redraw!') return info() end },
  { 'w$', function() return fn.line('w$') end }, { 'L', function() cmd('normal! L') return fn.getpos('.') end }, { 'M', function() cmd('normal! M') return fn.getpos('.') end }, { 'C-f', function() cmd('exe "normal! \\<C-f>"') return info() end }, { 'C-d', function() cmd('exe "normal! \\<C-d>"') return info() end }, { 'C-b', function() cmd('exe "normal! G\\<C-b>"') return info() end }, { 'zb', function() cmd('normal! 25Gzb') return info() end }, { 'zz', function() cmd('normal! 25Gzz') return info() end }, { '5gj', function() cmd('normal! 5gj') return fn.getpos('.') end }, { '9j', function() cmd('normal! 9j') return fn.getpos('.') end },
  { 'height', function() return { api.nvim_win_text_height(main, {}), api.nvim_win_text_height(main, { start_row = 1, end_row = 9 }), api.nvim_win_text_height(main, { max_height = 9 }) } end }, { 'screenpos', function() return { fn.screenpos(main, 2, 40), fn.screenpos(main, 5, 1), fn.winline() } end }, { 'folds', function() return { fn.foldclosed(5), fn.foldclosedend(3), fn.foldtextresult(2), fn.foldlevel(9) } end }, { ']s', function() cmd('setl spell | normal! ]s') return fn.getpos('.') end }, { 'mouse', function() api.nvim_input_mouse('left', 'press', '', 0, 5, 3) return fn.getmousepos() end }, { 'stl', function() return api.nvim_eval_statusline('%{v:lua.Expr("statusline","S")}%P %p %l', { winid = main }) end },
}
local n = 0
for _, s in ipairs(setups) do for _, h in ipairs(hooks) do for _, c in ipairs(changes) do for _, w in ipairs({ 'first', 'each', 'line 5', 'third' }) do for _, l in ipairs(looks) do
  n = n + 1
  local name = table.concat({ s[1], h, c[1], w, l[1] }, ' | ')
  if n > START and (always[name] or n % parts == part) and (not vim.env.ONLY or name:find(vim.env.ONLY, 1, true)) then
    F:write('at ', name, ' #', n, '\n')
    reset() local ok, err = pcall(cmd, s[2]) if not ok then F:write('  BUILD ', show(err), '\n') end
    pcall(install, h) if l[1] ~= 'redraw!' and n % 3 > 0 then cmd('redraw') end
    fired, when, change, log = 0, w, c[2], {} hook = h
    local got = { pcall(l[2]) }
    if not got[1] then got[2] = tostring(got[2]):match('E%d+.*') or got[2] end
    F:write('  got ', show(got), '\n')
    pcall(cmd, 'redraw') hook = nil
    F:write('  err ', show(log), ' ', vim.v.errmsg, '\n') vim.v.errmsg = ''
    if api.nvim_win_is_valid(main) then F:write('  info ', show(info()), '\n') end
    for i, x in ipairs(screen()) do F:write('  ', i, ' ', x, '\n') end
    F:write('  fired ', fired, '\n')
  end
end end end end end
F:write('DONE\n') F:close() cmd('qa!')
"""


def run(binary: str, home: Path, part: str, only: str | None) -> dict[str, str]:
    """What each case left. An editor that dies goes on behind the case it died in."""
    home.mkdir(parents=True)
    script, out = home / "s.lua", home / "out"
    script.write_text(SCRIPT)
    out.touch()
    number, _, count = part.partition("/")
    env = {**editor_env(binary, home), "OUT": str(out), "PART": number, "PARTS": count, "ALWAYS": "\n".join(ALWAYS)}
    if only:
        env["ONLY"] = only
    start, text = "0", ""
    while not text.endswith("DONE\n"):
        command = [binary, "--clean", "--headless", "-n", "-i", "NONE", "-S", str(script)]
        end = subprocess.run(command, env={**env, "START": start}, stdin=subprocess.DEVNULL, capture_output=True, timeout=1800, cwd=home)
        text = out.read_text(errors="replace")
        last = re.findall(r"^at .* #(\d+)$", text, re.M)
        if not text.endswith("DONE\n"):
            if not last or last[-1] == start:
                raise SystemExit(f"{binary} ends with {end.returncode}: {end.stderr.decode(errors='replace')[-600:]}")
            start = last[-1]
            with out.open("a") as more:
                more.write(f"  DIED {end.returncode}\n")
    rows = re.split(r"^at (.*) #\d+\n", text.removesuffix("DONE\n"), flags=re.M)
    return dict(zip(rows[1::2], rows[2::2]))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary")
    parser.add_argument("--part", default="3/401")
    parser.add_argument("--only")
    options = parser.parse_args()
    with tempfile.TemporaryDirectory() as folder, ThreadPoolExecutor(2) as pool:
        ends = [
            pool.submit(run, binary, Path(folder) / name, options.part, options.only)
            for name, binary in (("a", str(Path(options.binary).absolute())), ("b", str(oracle_path())))
        ]
        ours, theirs = (end.result() for end in ends)
    failed = 0
    for name, row in ours.items():
        if "  DIED" not in row and (FREED.search(name) or row == theirs[name]):
            continue
        failed += 1
        if failed <= 12:
            print(f"FAIL {name}")
            pairs = zip(theirs[name].splitlines(), row.splitlines())
            for theirs_line, ours_line in [pair for pair in pairs if pair[0] != pair[1]][:4]:
                print(f"  nvim {theirs_line[:220]}\n  rvim {ours_line[:220]}")
            if "  DIED" in row:
                print("  rvim died")
    print(f"{len(ours)} cases, {failed} differ")
    return 1 if failed or ours.keys() != theirs.keys() else 0


if __name__ == "__main__":
    sys.exit(main())
