#!/usr/bin/env python3
"""API values that are copied, split or typed: nvim__id*, nvim_get_mode, nvim_feedkeys, nvim_paste,
nvim_strwidth, nvim_get_mark, nvim_set_client_info and friends give the result and the error text of
nvim 0.12.6 for right, wrong and edge values, from Lua and over RPC."""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from defaults_harness import merged_runtime, resolve_binary  # noqa: E402

ORACLE = Path(os.environ.get("ORACLE_NVIM", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

PROBE = r"""
local out = {}
vim.o.swapfile = false
local function put(name, ...)
  out[#out + 1] = name .. ' => ' .. vim.inspect({ ... }, { newline = ' ', indent = '' })
end
local child = vim.fn.jobstart({ vim.v.progpath, '--clean', '-n', '-i', 'NONE', '--headless', '--embed' }, { rpc = true })
local function call(name, ...)
  local args = { ... }
  put('lua ' .. name .. ' ' .. vim.inspect(args, { newline = ' ', indent = '' }):sub(1, 90), pcall(vim.api[name], ...))
  put('rpc ' .. name, pcall(vim.rpcrequest, child, name, ...))
end
local deep = 'leaf'
for i = 1, 20 do deep = i % 2 == 0 and { deep, i } or { k = deep } end
local many = {}
for i = 1, 5000 do many[i] = i % 3 == 0 and ('s' .. i) or i % 3 == 1 and i or { i } end
local values = {
  vim.NIL, true, false, 0, -1, 2 ^ 53, 1.5, '', 'text', 'a\0b', '\0', '한글🙂', { }, vim.empty_dict(), { 1, 'x', { 2, { 'y\0z' } } },
  { a = 1, b = { c = {}, d = vim.empty_dict() } }, { [''] = 1 }, { ['k\0ey'] = 'v' }, { ['한'] = { 1 } }, deep, many, ('x'):rep(100000),
}
for _, v in ipairs(values) do
  call('nvim__id', v)
  call('nvim__id_array', v)
  call('nvim__id_dict', v)
  call('nvim_strwidth', v)
  call('nvim_set_var', 'copied', v)
  call('nvim_get_var', 'copied')
end
for _, f in ipairs({ 0, -0.5, 1e300, 'x' }) do call('nvim__id_float', f) end
local t, v = vim.type_idx, vim.val_idx
for _, f in ipairs({
  { [t] = vim.types.float, [v] = 3.5 }, { [t] = vim.types.float, [v] = 3 }, { [t] = vim.types.float }, { [t] = vim.types.float, [v] = 'x' },
  { [t] = vim.types.float, [v] = 1, 2 }, { [t] = vim.types.array }, { [t] = vim.types.dictionary, [v] = 1 }, {}, { 1 }, { a = 1 }, '1', true, vim.NIL, add,
}) do
  put('float ' .. vim.inspect(f, { newline = ' ', indent = '' }), pcall(vim.api.nvim__id_float, f))
  put('bounds', pcall(vim.api.nvim_ui_pum_set_bounds, 1.0, f, 1.0, 1.0))
end
put('float nil', pcall(vim.api.nvim__id_float, nil)) put('float none', pcall(vim.api.nvim__id_float))
for i = 1, 60 do deep = { deep, i } end
put('80 levels', vim.api.nvim__id(deep)) -- over RPC nvim closes the channel
-- a copy has its own references
local function add(a) return a + 1 end
local copy = vim.api.nvim__id({ add, { f = add } })
for _ = 1, 20 do vim.api.nvim__id({ add, { f = add } }); collectgarbage() end
put('references', copy[1](1), copy[2].f(2), copy[1] == add)
local before = vim.api.nvim__stats().lua_refcount
for _ = 1, 50 do vim.api.nvim__id({ add, { f = add } }) end
put('no reference is lost', vim.api.nvim__stats().lua_refcount - before)
for i = 1, 5 do
  local v = { ('n'):rep(i * 1000), { [('k'):rep(i * 500)] = many } }
  put('large ' .. i, vim.deep_equal(vim.api.nvim__id(v), v), vim.deep_equal(vim.rpcrequest(child, 'nvim__id', v), v))
end
-- modes and typed keys
call('nvim_get_mode')
for _, step in ipairs({ { 'v', 'x' }, { 'V', 'x' }, { 'i', 'x' }, { '\22', 'x' }, { 'd', 'x' }, { 'R', 'x' }, { 'gR', 'x' }, { ':', 'x' } }) do
  put('mode of ' .. vim.fn.keytrans(step[1]) .. step[2], pcall(function()
    vim.api.nvim_feedkeys(step[1], step[2]:sub(1, 1) == 'x' and 'n' or '', false)
    vim.api.nvim_feedkeys(vim.keycode('<Cmd>let g:seen = nvim_get_mode()<CR><Esc>'), 'nx', false)
    return vim.g.seen, vim.api.nvim_get_mode()
  end))
end
local feeds = { '', 'ihello', 'ia\0b', 'i한글é', 'i\128\253\53x', 'i\128', 'ixé\128\254Xy', 'i' .. ('w'):rep(3000) }
for _, keys in ipairs(feeds) do
  for _, mode in ipairs({ 'nx', 'mx', 'tx', 'nix', 'x\0', '', 'zq' }) do
    for _, escape in ipairs({ true, false }) do
      -- unescaped, a K_SPECIAL byte takes the next two from the keys that follow
      if escape or not keys:find('\128') then
        vim.cmd('enew!')
        put(('feed %s %s %s'):format(vim.inspect(keys:sub(1, 20)), vim.inspect(mode), escape), pcall(vim.api.nvim_feedkeys, keys, mode, escape))
        pcall(vim.api.nvim_feedkeys, vim.keycode('<Esc>'), 'nx', false)
        put('text', vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.api.nvim_get_mode())
      end
    end
  end
end
for _, keys in ipairs({ 'ilow<lt>', '\27', 'ia\0b\27', 'i한\27' }) do
  for _, escape in ipairs({ true, false }) do
    put('low level', pcall(vim.rpcrequest, child, 'nvim_feedkeys', keys, 'L', escape))
    put('text', vim.rpcrequest(child, 'nvim_get_mode'), vim.rpcrequest(child, 'nvim_buf_get_lines', 0, 0, -1, false))
  end
end
vim.rpcrequest(child, 'nvim_input', '<Esc>')
-- paste, whole and in phases
for _, text in ipairs({ '', 'one', 'a\nb', 'a\r\nb\rc\n', '\n', '\0x\n\0', '한\n글', ('l\n'):rep(400) }) do
  for _, crlf in ipairs({ true, false }) do
    vim.cmd('enew!')
    put('paste', pcall(vim.api.nvim_paste, text, crlf, -1))
    put('phases', pcall(vim.api.nvim_paste, text, crlf, 1), pcall(vim.api.nvim_paste, text, crlf, 2), pcall(vim.api.nvim_paste, 'end', crlf, 3))
    put('pasted', vim.api.nvim_buf_get_lines(0, 0, -1, false))
    put('rpc paste', pcall(vim.rpcrequest, child, 'nvim_paste', text, crlf, -1), vim.rpcrequest(child, 'nvim_buf_get_lines', 0, 0, -1, false))
  end
end
for _, phase in ipairs({ -2, 4, 99, 'x' }) do call('nvim_paste', 'x', true, phase) end
local paste = vim.paste
vim.paste = function() return false end
put('refused paste', pcall(vim.api.nvim_paste, 'x', true, 1), pcall(vim.api.nvim_paste, 'x', true, 2), pcall(vim.api.nvim_paste, 'x', true, 3))
vim.paste = function() error('no paste') end
local _, message = pcall(vim.api.nvim_paste, 'x', true, -1)
put('failing paste', message:match('[^\n]*no paste'):gsub('^.*/', ''))
vim.paste = paste
-- marks, directories, colours, statuslines, channels
vim.cmd('enew!'); vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'one', 'two' }); vim.cmd('normal! jlmA')
for _, name in ipairs({ 'A', 'B', '0', 'a', '', 'AB', '\0', '한', 5 }) do
  call('nvim_get_mark', name, {}); call('nvim_del_mark', name)
end
for _, dir in ipairs({ '', '/', '/nonexistent/x', '/\0tmp', ('d'):rep(5000), 7 }) do call('nvim_set_current_dir', dir) end
for _, name in ipairs({ 'Red', 'red', '#ff0000', '', 'nope', 'Red\0x' }) do call('nvim_get_color_by_name', name) end
for _, o in ipairs({ {}, { highlights = true }, { maxwidth = 3 }, { fillchar = '한' }, { fillchar = 'ab' }, { use_tabline = true, highlights = true }, { bad = 1 }, { winid = 9999 } }) do
  call('nvim_eval_statusline', '%#Error#%f%=%l한\0x', o)
end
local client = vim.rpcrequest(child, 'nvim_get_chan_info', 0)
put('client before', client.client, client.mode)
for _, c in ipairs({ { 'me', { minor = 2 }, 'ui', vim.empty_dict(), vim.empty_dict() }, { '', { major = 3, x = 'y' }, 'remote', { m = { async = true, nargs = { 0, 2 } } }, { license = 'l\0m' } },
  { 'a\0b', vim.empty_dict(), 'bad', vim.empty_dict(), vim.empty_dict() }, { 'x', 1, 'ui', {}, {} } }) do
  put('client', pcall(vim.rpcrequest, child, 'nvim_set_client_info', unpack(c)))
  put('client after', vim.rpcrequest(child, 'nvim_get_chan_info', 0).client)
end
for _, id in ipairs({ -1, 0, 99, 'x' }) do call('nvim_get_chan_info', id); call('nvim_chan_send', id, 'x'); call('nvim_chan_send', id, '') end
call('nvim__get_runtime', { 'nofile' }, true, {})
call('nvim_get_runtime_file', 'nofile\0x', true)
-- files that are found: the first one or all, a name with a NUL, and none
local function tails(files) return vim.tbl_map(function(f) return vim.fn.fnamemodify(f, ':t') end, files) end
for _, name in ipairs({ 'syntax/vim.vim', 'syntax/vim.vim\0x', 'syntax/vim.vim syntax/c.vim', 'ftplugin/c*.vim' }) do
  for _, all in ipairs({ true, false }) do put('runtime ' .. name, tails(vim.api.nvim_get_runtime_file(name, all))) end
end
put('rtp', #vim.api.nvim_list_runtime_paths() == #vim.api.nvim_get_runtime_file('', true))
-- the directories themselves differ: a binary in target/ has no lib/nvim next to it
put('first rtp', #vim.api.nvim_get_runtime_file('', false) == #vim.api.nvim_get_runtime_file('', true))
-- keys with nothing and with each of the flags (nvim never returns from keys with a NUL)
for _, flags in ipairs({ { true, true, true }, { true, false, true }, { true, true, false }, { false, false, false } }) do
  for _, keys in ipairs({ '', '<CR>x', '<lt>a', '<C-Space>', '\128' }) do call('nvim_replace_termcodes', keys, unpack(flags)) end
end
-- a mark without a buffer keeps its file; a mark of a wiped buffer
local shada = vim.fn.tempname(); local shada_option = vim.o.shada; vim.o.shada = "'100,f1"
vim.cmd('edit ' .. vim.fn.tempname() .. '-marked'); vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'one', 'two' })
vim.cmd('normal! jlmG')
put('mark', #vim.api.nvim_get_mark('G', {})[4] > 0, vim.api.nvim_get_mark('G', {})[1])
vim.cmd('silent write'); vim.cmd('wshada! ' .. shada); vim.cmd('bwipeout!'); vim.cmd('delmarks G | rshada! ' .. shada)
local got = vim.api.nvim_get_mark('G', {})
put('mark of a file', got[1], got[2], got[4]:sub(-7)); vim.o.shada = shada_option
-- files that `:syntax include` finds in 'runtimepath', and one that is not there
put('include', pcall(vim.cmd, 'syntax include @probe syntax/diff.vim'))
put('include', pcall(vim.cmd, 'syntax include @probe syntax/no-such-file.vim'))
put('children', pcall(vim.api.nvim_get_proc_children, 0), pcall(vim.api.nvim_get_proc_children, -1))
put('atomic', pcall(vim.rpcrequest, child, 'nvim_call_atomic', { { 'nvim__id', { { 1, { a = 'b\0c' } } } }, { 'nvim_strwidth', { 1 } }, { 'nvim_get_mode', {} } }))
put('atomic', pcall(vim.rpcrequest, child, 'nvim_call_atomic', { { 'nvim__id_array', { many } }, { 'nvim_get_mode', {} } }))
-- contexts: what they keep, what a wrong one says, and an entry that is replaced while others stand
local function viml(expression) put(expression, pcall(vim.api.nvim_eval, expression)) end
vim.cmd('let g:Kept = 1 | func! CtxFunc()\nreturn 7\nendfunc')
vim.fn.setreg('a', { 'one', 'two' }, 'l')
vim.fn.ctxpush({ 'regs' })
vim.fn.ctxpush({ 'funcs', 'sfuncs' })
viml("[ctxsize(), len(ctxget(1).regs) > 0, ctxget(0).regs, filter(ctxget().funcs, 'v:val =~ \"CtxFunc\"')]")
viml("ctxset({'regs': [1]})")
viml("ctxset({'regs': 5, 'other': ['x'], 'funcs': [3, v:null, 'let g:ran = 1']}, 1)")
viml("[ctxsize(), ctxget(1), len(ctxget(0).funcs) > 0]")
viml("ctxset({}, 2)")
viml("ctxget(-1)")
viml("ctxset([])")
vim.cmd('delfunc CtxFunc')
viml("[ctxpop(), exists('*CtxFunc'), ctxsize()]")
viml("[ctxset({}), ctxpop(), ctxpop()]")
call('nvim_load_context', { jumps = { {} } })
call('nvim_load_context', { funcs = { 'let g:loaded = 2' } })
put('loaded', vim.g.loaded, #vim.api.nvim_get_context({ types = { 'gvars' } }).gvars > 0)
-- the error of a request names the client that answers it
viml('rpcrequest(' .. child .. ", 'nope')")
vim.rpcrequest(child, 'nvim_exec_lua', "vim.rpcrequest(1, 'nvim_set_client_info', 'peer', {}, 'host', {}, {})", {})
viml('rpcrequest(' .. child .. ", 'nope')")
viml('rpcrequest(' .. child .. ", 'nvim_command', 'throw \"a\"')")
put('peer', vim.api.nvim_get_chan_info(child).client)
io.stdout:write(table.concat(out, '\n') .. '\n')
"""

TEXT_PROBE = r"""
local out = {}
vim.o.swapfile = false
local function put(name, ...)
  out[#out + 1] = name .. ' => ' .. vim.inspect({ ... }, { newline = ' ', indent = '' })
end
-- text of a buffer: every way a line is put together, with listeners, marks, undo and byte offsets
local function text_rows(name, lines, setup)
  local buf = vim.api.nvim_create_buf(true, false)
  vim.api.nvim_set_current_buf(buf)
  if setup then setup(buf) end
  local events = {}
  if lines then vim.api.nvim_buf_set_lines(buf, 0, -1, true, lines) end
  vim.api.nvim_buf_attach(buf, false, {
    on_bytes = function(_, _, _, ...) events[#events + 1] = { 'bytes', ... } end,
    on_lines = function(_, _, _, first, last, new, size)
      events[#events + 1] = { 'lines', first, last, new, size, vim.api.nvim_buf_get_lines(buf, first, new, false) }
    end,
  })
  pcall(vim.api.nvim_buf_set_mark, buf, 'a', 1, 2, {})
  local ns = vim.api.nvim_create_namespace('text_rows')
  pcall(vim.api.nvim_buf_set_extmark, buf, ns, 0, 1, { end_row = 0, end_col = 2 })
  local function step(what, f, ...)
    pcall(vim.api.nvim_win_set_cursor, 0, { math.min(2, vim.api.nvim_buf_line_count(buf)), 3 })
    local ok, err = pcall(f, buf, ...)
    local offsets = {}
    for l = 1, vim.api.nvim_buf_line_count(buf) + 1 do offsets[l] = vim.fn.line2byte(l) end
    put(name .. ' ' .. what, ok, err, vim.api.nvim_buf_get_lines(buf, 0, -1, true), events, offsets,
      vim.api.nvim_win_get_cursor(0), vim.api.nvim_buf_get_mark(buf, 'a'),
      vim.api.nvim_buf_get_extmarks(buf, ns, 0, -1, { details = true }))
    events = {}
  end
  local set_text, set_lines, get_text = vim.api.nvim_buf_set_text, vim.api.nvim_buf_set_lines, vim.api.nvim_buf_get_text
  step('insert', set_text, 0, 1, 0, 1, { 'XY' })
  step('same line again', set_text, 0, 3, 0, 3, { 'z' })
  step('cut', set_text, 0, 0, 0, 2, {})
  step('at the end', set_text, 0, -1, 0, -1, { 'tail' })
  step('NUL', set_text, 0, 1, 0, 2, { 'a\0b\0' })
  step('other line', set_text, 1, 0, 1, 1, { '한글' })
  step('split', set_text, 1, 1, 1, 2, { 'p\0q', '', 'long' .. ('y'):rep(200), 'r\0' })
  step('join', set_text, 0, 2, 2, 0, { '+' })
  step('two for two', set_text, 0, 1, 1, 1, { 'one', 'two' })
  step('column', set_text, 0, 9999, 0, 9999, { 'x' })
  step('end column', set_text, 0, 0, 0, 9999, { 'x' })
  step('order', set_text, 0, 2, 0, 1, { 'x' })
  step('order of lines', set_text, 1, 0, 0, 0, { 'x' })
  step('row', set_text, 99, 0, 99, 0, { 'x' })
  step('line break', set_text, 0, 0, 0, 0, { 'a\nb' })
  step('number', set_text, 0, 0, 0, 0, { 1 })
  step('set_lines', set_lines, 0, 1, true, { 'n\0m', ('w'):rep(300), 'end' })
  step('set_lines same', set_lines, 1, 2, true, { 'short' })
  step('set_lines less', set_lines, 0, 2, true, { 'x' })
  step('set_lines none', set_lines, 0, 1, true, {})
  for _, range in ipairs({ { 0, 0, 0, -1 }, { 0, 1, 1, 1 }, { 0, 0, -1, -1 }, { 0, 2, 0, 1 }, { 0, -2, 0, -1 }, { 1, 0, 0, 0 }, { 0, 0, 99, 0 }, { 0, 99, 1, 0 } }) do
    local a, b, c, d = unpack(range)
    put(name .. ' get_text', pcall(get_text, buf, a, b, c, d, {}))
  end
  for _ = 1, 5 do step('undo', function() vim.cmd('silent undo') end) end
  step('redo', function() vim.cmd('silent redo') end)
  vim.bo[buf].modifiable = false
  step('not modifiable', set_text, 0, 0, 0, 0, { 'x' })
  vim.api.nvim_buf_delete(buf, { force = true })
end
text_rows('text', { 'first line', 'second line', 'third' })
text_rows('empty', nil)
local dropped = vim.fn.tempname()
vim.fn.writefile({ 'ab\255cdef', 'xy\255' }, dropped)
text_rows('dropped', nil, function() vim.cmd('silent edit ++enc=utf-8 ++bad=drop ' .. dropped) end)
-- FileChangedRO changes the lines while the text is on its way: the parts around it are the old ones
for i, change in ipairs({
  "vim.fn.setline(1, 'changed by the event')",
  "vim.fn.setline(1, 'x')",
  "vim.fn.append(0, 'above')",
  "vim.fn.setline(2, 'other')",
  "vim.bo.readonly = false",
}) do
  for _, at in ipairs({ { 0, 2, 0, 4, { 'NEW' } }, { 0, 0, 0, 0, {} }, { 0, 2, 1, 3, { 'a', 'b' } }, { 0, 3, 0, 5, { 'a', 'b' } } }) do
    local buf = vim.api.nvim_create_buf(true, false)
    vim.api.nvim_set_current_buf(buf)
    vim.api.nvim_buf_set_lines(buf, 0, -1, true, { 'first line', 'second line' })
    vim.bo[buf].modified = false
    vim.bo[buf].readonly = true
    local fired = 0
    vim.api.nvim_create_autocmd('FileChangedRO', { buffer = buf, callback = function()
      fired = fired + 1
      load(change)()
    end })
    for _ = 1, 2 do
      local ok, err = pcall(vim.api.nvim_buf_set_text, buf, unpack(at))
      put('readonly ' .. i, ok, err, fired, vim.api.nvim_buf_get_lines(buf, 0, -1, true))
    end
    vim.api.nvim_buf_delete(buf, { force = true })
  end
end
put('rename', pcall(vim.api.nvim_buf_set_name, 0, 'some\0thing'), vim.fn.fnamemodify(vim.api.nvim_buf_get_name(0), ':t'))
io.stdout:write(table.concat(out, '\n') .. '\n')
"""


def run(binary: Path, base: Path, runtime: Path | None, probe: str = PROBE) -> list[str]:
    script = base / "probe.lua"
    script.write_text(probe)
    env = editor_env(binary)
    env.update({f"XDG_{n}_HOME": str(base / n.lower()) for n in ("CACHE", "CONFIG", "DATA", "STATE")})
    if runtime:
        env["VIMRUNTIME"] = str(runtime)
    r = subprocess.run(
        [str(binary), "--clean", "-n", "-i", "NONE", "--headless", "-l", str(script)],
        env=env, cwd=base, capture_output=True, text=True, errors="replace", timeout=120,
        stdin=subprocess.DEVNULL,
    )
    assert r.returncode == 0, f"{binary}: rc={r.returncode}\n{r.stderr[-2000:]}"
    return r.stdout.splitlines()


def main() -> int:
    binary = resolve_binary(sys.argv)
    assert ORACLE.is_file(), f"nvim 0.12.6 oracle not found: {ORACLE}"
    with tempfile.TemporaryDirectory(prefix="rvi-api-copy-") as tmp:
        base = Path(tmp).resolve()
        runtime = merged_runtime(base)
        got, want = [], []
        for probe in (PROBE, TEXT_PROBE):
            got += run(binary, base, runtime, probe)
            want += run(ORACLE, base, None, probe)
    differ = [(g, w) for g, w in zip(got, want) if g != w]
    for g, w in differ[:10]:
        print(f"  rvi:  {g[:300]}\n  nvim: {w[:300]}")
    assert not differ and len(got) == len(want), f"{len(differ)} lines differ"
    assert sum(" => " in line for line in want) > 200, "the probe did not run to its end"
    print(f"api_value_copy_parity: ok ({len(want)} lines match nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
