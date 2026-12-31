#!/usr/bin/env python3
"""The tag stack of a window acts as in nvim 0.12.6.

Covers a full stack, tags that replace the ones that were left, a cancelled :tselect, settagstack()
with every action and wrong values, 'tagfunc' data and a 'tagfunc' that closes the window,
autocommands that change the stack during a jump, splits, deleted buffers, moved lines, the preview
tag and :mksession.

Usage: tag_stack_parity.py RVIM
"""
import pathlib
import re
import subprocess
import sys
import tempfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ORACLE = pinned_nvim()
SCRIPT = r"""
local fn, api, out = vim.fn, vim.api, {}
local function log(...) out[#out + 1] = table.concat(vim.tbl_map(tostring, { ... }), ' ') end
local function stack(win)
  local s, names = fn.gettagstack(win or 0), {}
  for _, t in ipairs(s.items) do
    local from = t.from
    from[1] = from[1] > 0 and fn.fnamemodify(fn.bufname(from[1]), ':t') or from[1]
    local file = t.bufnr > 0 and fn.fnamemodify(fn.bufname(t.bufnr), ':t') or t.bufnr
    names[#names + 1] = ('%s#%d@%s<%s>[%s]'):format(t.tagname, t.matchnr, file, table.concat(from, ','), t.user_data or '-')
  end
  log('  stack', s.length, s.curidx, table.concat(names, ' '))
end
local function try(cmd)
  local ok, err = pcall(api.nvim_exec2, cmd, { output = true })
  log('>', cmd, ok and vim.inspect(err.output) or err)
end
local function tags() try('tags') end
local function step(name, body)
  log('--', name)
  vim.cmd('silent! tabonly | silent! only | silent! %bwipe! | edit main.txt | set tagfunc= tags=./tags,tags')
  fn.settagstack(0, { items = {} }, 'r')
  local ok, err = pcall(body)
  if not ok then log(err) end
  stack() tags()
  log('  at', fn.fnamemodify(fn.bufname(), ':t'), fn.line('.'), fn.col('.'), #api.nvim_list_wins())
end
local function at(line, col) fn.cursor(line, col or 1) end

step('a full stack', function()
  for i = 1, 23 do vim.cmd('edit! main.txt') at(i, i % 5 + 1) try('tag t' .. i) end
  stack()
  try('5pop') stack() try('tag') try('2tag') try('9pop') try('30pop') try('tag') try('99tag')
end)
step('a new tag replaces the ones that were left', function()
  for i = 1, 5 do at(i) try('tag t' .. i) end
  try('3pop') stack() try('tag t9') stack() try('pop') try('pop') try('pop') try('pop') try('pop')
  try('tag nowhere') stack()
end)
step('a cancelled choice', function()
  for i = 1, 4 do at(i, 2) try('tag t' .. i) end
  try('3pop') try('tag t7') stack()
  for _, keys in ipairs { ':tselect many\r\r', ':tselect many\r2\r', ':tjump many\rq\r', ':tselect\r3\r', ':tselect\r\r' } do
    fn.feedkeys(keys, 'tx') stack()
  end
  try('pop') fn.feedkeys(':tselect other\r\r', 'tx') stack()
end)
step('matches of a tag', function()
  at(3) try('tag many') try('tnext') try('tnext') try('tnext') stack() try('tprev') try('trewind') try('tprev')
  try('tlast') stack() try('tag gone') stack() try('tprev') try('2tag gone') stack() try('2tag many') stack() try('ltag many') log(vim.inspect(fn.getloclist(0, { title = 1 })))
end)
step('settagstack', function()
  local item = function(name, extra) return vim.tbl_extend('force', { tagname = name, from = { fn.bufnr(), 4, 3, 0 } }, extra or {}) end
  local set = function(...) local ok, r = pcall(fn.settagstack, 0, ...) log('  set', ok, r) stack() end
  set({ items = { item('a'), item('b', { matchnr = 3, bufnr = fn.bufnr(), user_data = 'data' }), item('c', { matchnr = -4 }) } }, 'r')
  set({ curidx = 2 }) set({ curidx = 0 }) set({ curidx = 99 }) set({ curidx = -7 }) set({ curidx = 2 })
  set({ items = { item('d') } }, 't') set({ curidx = 1 }) set({ items = { item('e') } }, 'a')
  set({ curidx = 2 }, 't') set({ items = {} }) set({}, 'r') set({ items = 'x' }) set({ items = { 1, 'x', {} } })
  set({ items = { { tagname = 'f' }, { from = { 0, 1, 1, 0 } }, { tagname = 'g', from = 5 }, { tagname = 'h', from = { 0, 2, vim.v.maxcol, 1 } } } })
  set({ items = { item('i', { user_data = 12 }), item(8) } }) set({}, 'x') set(3)
  local many = {}
  for i = 1, 45 do many[i] = item('n' .. i, { user_data = 'u' .. i }) end
  set({ items = many }) set({ items = many }, 'r') set({ curidx = 4 }) set({ items = { many[1] } }, 't')
  log(vim.inspect(fn.gettagstack(99)), fn.settagstack(99, {}))
end)
step('tagfunc', function()
  _G.calls = {}
  function _G.Tags(pat, flags, info)
    log('  tagfunc', pat, flags, info.user_data, info.buf_ffname and fn.fnamemodify(info.buf_ffname, ':t'))
    local ok, err = pcall(fn.settagstack, 0, { items = {} }, 'r') log('  inside', ok, err)
    return { { name = pat, filename = 'b.txt', cmd = '2', user_data = 'first ' .. pat }, { name = pat, filename = 'c.txt', cmd = '3' } }
  end
  vim.bo.tagfunc = 'v:lua.Tags' vim.go.tagfunc = 'v:lua.Tags'
  try('tag x') vim.bo.tagfunc = 'v:lua.Tags' stack() try('tnext') stack() try('tag y') try('pop') try('tag') try('pop') try('pop') try('tag z') stack()
end)
step('tagfunc wipes its buffer', function()
  local wipe, data = false, 'one'
  function _G.Wipe(pat, flags, info)
    log('  tagfunc', pat, info.user_data) if wipe then vim.cmd('silent! bwipe!') end
    return { { name = pat, filename = 'b.txt', cmd = '2', user_data = data } }
  end
  local tag = function(name) vim.bo.tagfunc = 'v:lua.Wipe' try('tag ' .. name) stack() end
  tag('t1') wipe = true tag('t2') wipe = false vim.cmd('enew!') tag('t3')
  data = nil wipe = true tag('t4') wipe = false vim.cmd('enew!') tag('t5') tag('t6')
end)
step('tagfunc closes the window', function()
  function _G.Close() vim.cmd('close') return { { name = 'x', filename = 'b.txt', cmd = '2' } } end
  vim.cmd('split') vim.go.tagfunc = 'v:lua.Close' vim.bo.tagfunc = 'v:lua.Close'
  try('tag x') log(#api.nvim_list_wins())
  function _G.Switch() vim.cmd('wincmd w') return { { name = 'x', filename = 'b.txt', cmd = '2' } } end
  vim.cmd('split') vim.go.tagfunc = 'v:lua.Switch' vim.bo.tagfunc = 'v:lua.Switch'
  try('tag x') for _, w in ipairs(api.nvim_list_wins()) do stack(w) end
end)
step('an autocommand changes the stack', function()
  for i = 1, 6 do at(i) try('tag t' .. i) end
  local once = function(f) api.nvim_create_autocmd('BufReadPost', { once = true, callback = f }) end
  vim.cmd('silent! bwipe! b.txt') stack()
  once(function() fn.settagstack(0, { items = {} }, 'r') end) try('tag t2') stack()
  try('tag t3') vim.cmd('silent! bwipe! b.txt') once(function() vim.cmd('split') fn.settagstack(0, { curidx = 1 }) end) try('tag t2') stack()
  vim.cmd('silent! bwipe! c.txt') once(function() vim.cmd('new') end) try('tag t3') stack()
end)
step('windows', function()
  for i = 1, 4 do at(i) try('tag t' .. i) end
  try('pop') vim.cmd('split') stack() try('tag t8') stack() vim.cmd('wincmd p') stack()
  try('stag t5') stack() vim.cmd('tab split') stack() vim.cmd('new') stack() vim.cmd('tabnew') stack()
  local w = api.nvim_open_win(0, true, { relative = 'editor', row = 1, col = 1, width = 9, height = 3 }) stack(w)
  try('tag t6') stack(w) vim.cmd('fclose!')
end)
step('buffers and lines', function()
  for i = 1, 6 do at(i + 4, 3) try('tag t' .. i) vim.cmd('edit main.txt') end
  api.nvim_buf_set_lines(0, 0, 0, false, { 'new', 'new' }) stack()
  vim.cmd('8delete') stack() vim.cmd('normal! 9GJ') stack() vim.cmd('undo') stack() vim.cmd('6,8move 1') stack()
  vim.cmd('split') vim.cmd('1delete') stack() vim.cmd('wincmd p') stack() vim.cmd('edit! b.txt') vim.cmd('1delete') stack()
  try('tag t1') try('tag t2') vim.cmd('bwipe! main.txt') stack() vim.cmd('bwipe! b.txt') stack()
end)
step('preview', function()
  at(2) try('ptag many') try('ptnext') stack() fn.feedkeys(':ptselect\r2\r', 'tx') fn.feedkeys(':ptselect many\r\r', 'tx') try('ptag many') try('pclose')
  try('ptnext') try('ptag') try('ptag nowhere') try('ptnext') vim.o.tagstack = false try('tag t3') try('ptag t4') vim.o.tagstack = true
end)
step('session', function()
  vim.o.sessionoptions = 'buffers,help' vim.o.runtimepath = fn.getcwd() .. '/rt'
  try('help stack-help') stack() vim.cmd('mksession! s.vim')
  log(table.concat(vim.tbl_filter(function(l) return l:find('help') end, fn.readfile('s.vim')), '|'))
  try('pop') vim.cmd('mksession! s.vim')
  log(table.concat(vim.tbl_filter(function(l) return l:find('^help') end, fn.readfile('s.vim')), '|'))
end)
out[#out + 1] = 'done'
fn.writefile(vim.split(table.concat(out, '\n'), '\n'), vim.env.OUT)
vim.cmd('qa!')
"""


def fixture(home: pathlib.Path) -> None:
    for name in ("main", "a", "b", "c", "d"):
        home.joinpath(f"{name}.txt").write_text("".join(f"{name} line {i}\n" for i in range(1, 40)))
    files = "abcd"
    tags = [f"t{i}\t{files[i % 4]}.txt\t{i}" for i in range(1, 26)]
    tags += [f"many\t{f}.txt\t{i}" for i, f in enumerate("abca", 5)] + ["other\td.txt\t7", "other\ta.txt\t8"]
    tags += ["gone\tmissing.txt\t1", "gone\ta.txt\t9", "gone\tnone.txt\t2"]
    home.joinpath("tags").write_text("\n".join(sorted(tags)) + "\n")
    doc = home / "rt/doc"
    doc.mkdir(parents=True)
    doc.joinpath("stack.txt").write_text("title\n\n\t\t*stack-help*\ntext\n")
    doc.joinpath("tags").write_text("stack-help\tstack.txt\t/*stack-help*\n")


def run(binary: str) -> list[str]:
    with tempfile.TemporaryDirectory() as directory:
        home = pathlib.Path(directory)
        fixture(home)
        script, out = home / "t.lua", home / "out"
        script.write_text(SCRIPT)
        try:
            result = subprocess.run(
                [binary, "--headless", "-n", "-i", "NONE", "--clean", "-S", str(script)],
                env=editor_env(binary, directory, OUT=str(out)),
                stdin=subprocess.DEVNULL,
                cwd=directory,
                capture_output=True,
                timeout=60,
            )
        except subprocess.TimeoutExpired:
            sys.exit(f"FAIL: {binary} did not end")
        text = out.read_text(errors="replace") if out.exists() else ""
        lines = re.sub(r"\S*/t\.lua", "t.lua", text).replace(str(home.resolve()), "~").splitlines()
        if lines[-1:] != ["done"]:
            sys.exit(f"FAIL: {binary} stopped after {lines[-3:]} {result.stderr[-300:]}")
        return lines


ours, oracle = run(str(pathlib.Path(sys.argv[1]).resolve())), run(str(ORACLE))
if "-v" in sys.argv:
    print("\n".join(oracle))
wrong = [(a, b) for a, b in zip(ours, oracle) if a != b]
for a, b in wrong[:10]:
    print(f"rvim: {a}\nnvim: {b}")
if wrong or len(ours) != len(oracle):
    sys.exit(f"FAIL: {len(wrong)} lines differ, {len(ours)} lines against {len(oracle)}")
tags = max(line.count("@") for line in ours)
if tags < 20:
    sys.exit(f"FAIL: no full stack was seen, only {tags} tags")
print(f"PASS: {len(ours)} lines")
