#!/usr/bin/env python3
"""The matches of a window act as in nvim 0.12.6.

Covers matchadd(), matchaddpos(), matchdelete(), clearmatches(), getmatches(), setmatches(),
matcharg() and :match: their errors, the order by priority, the `window` argument, splits, tab pages
and closed windows; and what is drawn: 'hlsearch' between the priorities, "conceal", patterns over
several lines, positions out of order, a folded line, and patterns that fail while they are drawn.

A 'foldexpr' that deletes the matches it is drawn with reads freed memory in nvim, so those steps are
only checked against what must come out.

Usage: window_match_list_parity.py RVIM
"""
import pathlib
import subprocess
import sys
import tempfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ORACLE = pinned_nvim()

COMMON = r"""
local fn, api, cmd = vim.fn, vim.api, vim.cmd
local out = io.open(vim.env.OUT, 'w')
local function say(...)
  local t = {}
  for i = 1, select('#', ...) do
    local v = select(i, ...)
    t[i] = type(v) == 'string' and v or vim.inspect(v, { newline = ' ', indent = '' })
  end
  out:write((table.concat(t, ' '):gsub('\n', '<NL>')), '\n')
end
local function try(text, f, ...)
  vim.v.errmsg = ''
  local ok, result = pcall(f, ...)
  if ok then say(text, '->', result, 'errmsg', vim.v.errmsg)
  else say(text, 'error', (tostring(result):gsub('^.-(Vim[%w():]*E?%d*)', '%1'))) end
end
local function call(expr) try(expr, fn.eval, expr) end
local function ex(text) try(':' .. text, cmd, text) end
-- What each cell of the first lines shows: runs of equal attributes.
local function screen(what, rows)
  cmd 'redraw!'
  for row = 0, rows - 1 do
    local runs, last = {}, nil
    for col = 0, vim.o.columns - 1 do
      local cell = api.nvim__inspect_cell(1, row, col)
      local attr = vim.inspect(cell[2], { newline = ' ', indent = '' })
      if attr ~= last then runs[#runs + 1] = ' ' .. attr .. ' ' last = attr end
      runs[#runs + 1] = cell[1]
    end
    say(what, row, (table.concat(runs):gsub('%s+', ' ')))
  end
end
local function text(...) api.nvim_buf_set_lines(0, 0, -1, true, { ... }) end
vim.o.columns, vim.o.lines = 40, 12
for i, name in ipairs { 'MA', 'MB', 'MC', 'MD' } do api.nvim_set_hl(0, name, { fg = i, bg = 16 * i }) end
"""

ERRORS = r"""
for _, id in ipairs { '0', '-2', '1', '2', '3', '-1', '4', '4', '5000', '2147483648', "'7'", '1.5', '[]', '{}' } do
  call("matchadd('MA', 'x', 10, " .. id .. ')')
  call("matchaddpos('MA', [1], 10, " .. id .. ')')
end
for _, group in ipairs { "''", "'NoSuchGroup'", "'9bad'", "'with space'", '7', '[]' } do
  call('matchadd(' .. group .. ", 'x')")
  call('matchaddpos(' .. group .. ', [1])')
end
for _, pattern in ipairs { "''", "'\\('", "'a\\{'", "'\\%['", "'[a'", "'\\%23'", '3', '[]', "'\\z(a\\)'", "'*'" } do
  call("matchadd('MA', " .. pattern .. ')')
end
for _, list in ipairs { "''", '1', '[]', '{}', '[[]]', '[0]', '[-1]', "['x']", '[[0, 1]]', '[[1, 0]]', '[[1, -1]]',
  '[[1, 2, 0]]', '[[1, 2, -1]]', '[[-1, 2]]', "[[1, 'x']]", "[['x']]", '[[1, 2, 3, 4]]', '[1, 0, 2]', '[3, [], 4]',
  '[3, {}]', '[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]' } do
  call("matchaddpos('MB', " .. list .. ')')
  call('getmatches()')
  cmd 'call clearmatches()'
end
for _, options in ipairs { "{'conceal': 'x'}", "{'conceal': ''}", "{'conceal': 'xy'}", "{'conceal': 3}", "{'conceal': '\u{ac00}'}",
  "{'window': 999999}", "{'window': 0}", "{'window': 1}", "{'window': -1}", "{'window': 'x'}", "{'window': []}", '[]', "'x'", '3', '{}' } do
  call("matchadd('MA', 'x', 0, -1, " .. options .. ')')
  call("matchaddpos('MA', [1], 0, -1, " .. options .. ')')
end
call "matchadd('MA', 'x', 'p')"
call "matchadd('MA', 'x', [])"
call "matchadd('MA')"
call 'getmatches()'
for _, id in ipairs { '0', '-1', '-2', '77777', '4', '4', '1', "'x'", '[]' } do call('matchdelete(' .. id .. ')') end
for _, win in ipairs { '0', '1', '-1', '999999', "'x'", '[]' } do
  call('matchdelete(4, ' .. win .. ')')
  call('getmatches(' .. win .. ')')
  call('clearmatches(' .. win .. ')')
  call('setmatches([], ' .. win .. ')')
end
for i = 0, 4 do call('matcharg(' .. i .. ')') end
ex 'match' ex 'match none' ex 'match NONE' ex 'match nonesuch /x/' ex 'match MA' ex 'match MA /x' ex 'match MA /x/ y'
ex 'match MA /x/ | let g:next = 1' ex 'match MA x\\(x' ex 'match MA /\\(/' ex 'match MA //' ex '4match MA /x/' ex '0match MA /y/'
ex '2match MB /two/' ex '3match MC +three+' ex 'match MA /a\\/b/' ex 'match MA /x/ " comment' ex 'match none | 2match none x'
for i = 0, 4 do call('matcharg(' .. i .. ')') end
call 'getmatches()' call 'g:next'
for _, id in ipairs { 1, 2, 3 } do call('matchdelete(' .. id .. ')') end
call "matchadd('MA', 'x', 10, 1)" call "matchadd('MA', 'x', 10, 3)" call 'getmatches()'
cmd 'call clearmatches()'
local good = "{'group': 'MA', 'pattern': 'x', 'priority': 3, 'id': 9}"
for _, list in ipairs { '[]', "''", '{}', '[1]', '[' .. good .. ', 3]', '[{}]', "[{'group': 'MA'}]", '[' .. good .. ", {'group': 'MA', 'priority': 1, 'id': 3}]",
  '[' .. good .. ', ' .. good .. ']', '[' .. good .. "]", "[{'group': 'MB', 'pos1': [2, 3], 'pos2': [1], 'pos4': [7], 'priority': -1, 'id': 1}]",
  "[{'group': 'MB', 'pos1': 2, 'priority': -1, 'id': 12}]", "[{'group': 'Gone', 'pattern': 'x', 'priority': 1, 'id': 3}]",
  "[{'group': 'MA', 'pattern': 'x', 'priority': 1, 'id': 0}]", "[{'group': 'MA', 'pattern': 'x', 'priority': 1, 'id': 5, 'conceal': 'z'}]" } do
  call('setmatches(' .. list .. ')')
  call('getmatches()')
end
"""

LISTS = r"""
local seed = 7
local function pick(n) seed = (seed * 1103515245 + 12345) % 2147483648 return math.floor(seed / 65536) % n + 1 end
cmd 'split | vsplit'
local groups = { 'MA', 'MB', 'MC', 'MD' }
local saved = {}
for step = 1, 400 do
  local wins = api.nvim_list_wins()
  local win, kind = wins[pick(#wins)], pick(12)
  if kind <= 4 then
    try('add', fn.matchadd, groups[pick(4)], 'p' .. step, pick(7) - 4, ({ -1, step, 3 + pick(40) })[pick(3)], { window = win })
  elseif kind <= 6 then
    try('pos', fn.matchaddpos, groups[pick(4)], { pick(9), { pick(9), pick(9) }, { pick(9), pick(9), pick(4) } }, pick(7) - 4, -1, { window = win })
  elseif kind == 7 then
    local list = fn.getmatches(win)
    try('delete', fn.matchdelete, #list > 0 and list[pick(#list)].id or pick(30), win)
  elseif kind == 8 then try('set', fn.setmatches, fn.getmatches(win), wins[pick(#wins)])
  elseif kind == 9 and pick(4) == 1 then fn.clearmatches(win)
  elseif kind == 10 and #wins < 5 then api.nvim_set_current_win(win) cmd(({ 'split', 'vsplit', 'tab split', 'new' })[pick(4)])
  elseif kind == 11 and #wins > 2 then
    api.nvim_win_close(win, true)
    call("matchadd('MA', 'x', 0, -1, {'window': " .. win .. '})')
    call('getmatches(' .. win .. ')') call('matchdelete(4, ' .. win .. ')') call('setmatches([], ' .. win .. ')')
  elseif kind == 12 then api.nvim_win_call(win, function() try('match', cmd, pick(3) .. 'match ' .. (pick(3) == 1 and 'none' or 'MA /m' .. step .. '/')) end) end
  local windows = {}
  for i, w in ipairs(api.nvim_list_wins()) do windows[i] = fn.getmatches(w) end
  say(step, kind, windows)
end
cmd 'tabonly | only | call clearmatches()'
-- A window that closes itself or others from an autocommand.
cmd 'split' fn.matchadd('MA', 'x')
cmd 'autocmd WinLeave * ++once call matchadd("MB", "leaving")'
cmd 'autocmd WinClosed * ++once call matchadd("MC", "closed") | call clearmatches()'
cmd 'close' call 'getmatches()'
"""

DRAWN = r"""
text('aaa bbb ccc bbb aaa', 'one two', 'three two one', 'bbb\tx\u{ac00}\u{ac00}y bbb', '', 'last')
cmd 'let @/ = "bbb" | set hlsearch'
screen('plain', 3)
for _, priority in ipairs { -1, 0, 1 } do
  fn.matchadd('MA', 'b\\+ c', priority) screen('priority ' .. priority, 2) fn.clearmatches()
end
fn.matchadd('MA', 'aaa', 5) fn.matchadd('MB', 'aa', 5) fn.matchadd('MC', 'a', 4) screen('same priority', 1)
fn.clearmatches()
fn.matchadd('MA', 'two\\nthree') fn.matchadd('MB', 'one\\_.*last', -5) screen('many lines', 7)
cmd 'normal! ggdd' screen('line deleted', 5) cmd 'normal! ggOaaa bbb ccc bbb aaa' cmd 'normal! 3GAzz' screen('changed', 6)
fn.clearmatches()
local id = fn.matchaddpos('MD', { { 1, 9, 3 }, { 1, 1, 2 }, { 1, 5 }, 2, { 3, 7, 100 }, { 1, 2, 4 }, { 4, 5, 3 }, 99 })
call 'getmatches()' screen('positions', 5) call 'getmatches()'
cmd 'normal! Gonew' screen('more lines', 7) call 'getmatches()'
fn.matchdelete(id) screen('no positions', 5)
fn.matchadd('MA', '^') fn.matchadd('MB', '$') fn.matchadd('MC', '\\ze two') screen('empty matches', 6) fn.clearmatches()
vim.wo.conceallevel, vim.wo.concealcursor = 2, 'nvic'
fn.matchadd('Conceal', 'b\\+', 10, -1, { conceal = '*' }) fn.matchadd('Conceal', 'two', 10) screen('conceal', 5)
fn.matchaddpos('Conceal', { { 1, 1, 2 }, { 4, 6, 4 } }, 20, -1, { conceal = '\u{ac00}' }) screen('conceal positions', 5)
vim.wo.conceallevel = 1 screen('conceal 1', 5) vim.wo.conceallevel = 0 fn.clearmatches()
cmd '2,3fold' fn.matchadd('MA', 'two\\_.*three') fn.matchadd('MB', 'three') screen('fold', 5) cmd 'normal! zE'
vim.wo.wrap = false cmd 'normal! gg' text(('ab '):rep(40), 'x') cmd 'normal! 60l' screen('scrolled', 2)
vim.wo.wrap = true screen('wrapped', 5) vim.wo.list = true screen('list', 4) vim.wo.list = false
cmd 'normal! ggVG' fn.clearmatches() fn.matchadd('MC', 'b') screen('visual', 3) cmd 'normal! \27'
cmd 'split' screen('split', 6) fn.matchadd('MD', 'a') screen('split match', 11) cmd 'close' screen('closed', 3)
cmd 'syntax on | syntax match Todo /ab/' fn.clearmatches() fn.matchadd('MA', 'b a') screen('syntax', 2) cmd 'syntax off'
-- A pattern that fails or takes too long is not drawn, and the others are.
fn.clearmatches() text(('x'):rep(200) .. 'y', 'bbb') vim.o.maxmempattern = 1
fn.matchadd('MA', '\\%#=1\\(x\\+\\)*z') fn.matchadd('MB', 'bbb')
vim.v.errmsg = '' screen('too much memory', 7) say(vim.v.errmsg) vim.v.errmsg = '' screen('again', 7) say(vim.v.errmsg)
call 'getmatches()'
vim.o.maxmempattern = 1000 fn.clearmatches() text(('x'):rep(28) .. 'y', 'bbb') vim.o.redrawtime = 1
fn.matchadd('MB', 'bbb') fn.matchadd('MA', '\\%#=1\\(x\\+x\\+\\)\\+z') screen('too slow', 3) vim.o.redrawtime = 2000
fn.clearmatches()
-- The engine of an automatic program changes while it is drawn.
text(('ab'):rep(30), 'cd') fn.matchadd('MA', '\\(a\\|b\\)\\{20,}') fn.matchadd('MB', '\\(c\\)\\@<=d') screen('engine', 3)
screen('engine again', 3) call 'getmatches()'
"""

FOLDS = r"""
text('one', 'two', 'one', 'two', 'three')
function _G.level(l)
  if l == vim.g.at then
    for _, m in ipairs(fn.getmatches()) do fn.matchdelete(m.id) end
    for i = 1, 40 do fn.matchadd('MB', 'one\\n\\?' .. i) end
    fn.clearmatches() fn.matchadd('MC', 'three')
  end
  return 0
end
for at = 1, 5 do
  vim.g.at = 0
  vim.wo.foldmethod = 'manual'
  fn.clearmatches() fn.matchadd('MA', 'one\\ntwo') fn.matchadd('MD', 'two') fn.matchaddpos('MB', { 3, 1 })
  cmd 'redraw!'
  vim.g.at = at
  vim.wo.foldmethod, vim.wo.foldexpr = 'expr', 'v:lua.level(v:lnum)'
  cmd 'redraw!' cmd 'redraw!'
  local list = fn.getmatches()
  say(#list, list[1].group, list[1].pattern, api.nvim__inspect_cell(1, 4, 0)[2].background or 'none', api.nvim__inspect_cell(1, 0, 0)[2].background or 'none')
end
"""


def run(binary, steps):
    with tempfile.TemporaryDirectory(prefix="rvim-match-list-") as directory:
        home = pathlib.Path(directory).resolve()
        script, out = home / "t.lua", home / "out"
        body = f"local ok, wrong = xpcall(function() {steps} end, debug.traceback)"
        script.write_text(f"{COMMON}{body}\nif not ok then say('error in the test', wrong) end\nout:close() cmd 'qa!'\n")
        try:
            result = subprocess.run(
                [binary, "--headless", "-n", "-i", "NONE", "--clean", "-S", str(script)],
                env=editor_env(binary, str(home), OUT=str(out)),
                stdin=subprocess.DEVNULL,
                cwd=home,
                capture_output=True,
                timeout=120,
            )
        except subprocess.TimeoutExpired as error:
            sys.exit(f"FAIL: {binary} did not end: {error.stderr}")
        if result.returncode or not out.exists():
            sys.exit(f"FAIL: {binary} ended with {result.returncode} {result.stderr[-300:]}")
        return out.read_text(errors="replace").splitlines()


binary = str(pathlib.Path(sys.argv[1]).resolve())
total = 0
for name, steps in (("errors", ERRORS), ("lists", LISTS), ("drawn", DRAWN)):
    ours, oracle = run(binary, steps), run(str(ORACLE), steps)
    if "-v" in sys.argv:
        print("\n".join(oracle))
    wrong = [(a, b) for a, b in zip(ours, oracle) if a != b]
    for a, b in wrong[:6]:
        print(f"rvim: {a[:600]}\nnvim: {b[:600]}")
    if wrong or len(ours) != len(oracle):
        sys.exit(f"FAIL: {name}: {len(wrong)} lines differ, {len(ours)} lines against {len(oracle)}")
    if any(line.startswith("error in the test") for line in ours):
        sys.exit(f"FAIL: {name}: {ours[-1]}")
    total += len(ours)

ours = run(binary, FOLDS)
if ours != ["1 MC three 48 none"] * 5:
    sys.exit(f"FAIL: a 'foldexpr' that changes the matches: {ours}")
print(f"PASS: {total + len(ours)} lines")
