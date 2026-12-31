#!/usr/bin/env python3
"""The error a failing vim.api (or other built-in Lua) call raises, against nvim 0.12.6.

Every parameter of every API function gets a value of each wrong type, and a list of calls fails
for its own reasons (a bad id, an unknown key, bad JSON, ..). The error is caught by pcall() and by
xpcall() with a traceback, and a smaller list is left to the editor: in a vim.schedule() callback,
an autocommand callback, a mapping, a timer, a fast callback and a `:lua` command. Text, v:errmsg and :messages are compared.
usage: lua_error_raise_parity.py [binary]
"""

import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
SCRIPT = r"""
vim.treesitter.language.add('lua', { path = vim.env.PARSER })
_G.parser = vim._create_ts_parser('lua')
_G.tree = _G.parser:parse(nil, 'local x = 1', true)
_G.query = vim._ts_parse_query('lua', '(identifier) @a')
local out = assert(io.open(vim.env.RESULT, 'w'))
out:setvbuf('line')
local function put(...)
  local line = table.concat(vim.tbl_map(tostring, { ... }), ' | ')
  out:write((line:gsub('0x%x+', 'ADDR'):gsub('\n', '\\n')), '\n')
end
local wrong = {
  { 'nil' }, { 'true', true }, { '1.5', 1.5 }, { '-7', -7 }, { '1e300', 1e300 }, { 'text', 'te\0xt' }, { 'list', { 1, 'a' } }, { 'dict', { zz = 1 } },
  { 'mixed', { 1, a = 2 } }, { 'function', put }, { 'userdata', vim.NIL }, { 'empty', {} }, { 'cdata', 5LL },
}
-- A type that the parameter takes would run the function.
local takes = {
  Integer = { ['-7'] = true }, Float = { ['1.5'] = true, ['-7'] = true, ['1e300'] = true }, String = { text = true },
  Boolean = { ['true'] = true, ['nil'] = true }, Array = { list = true, empty = true }, Dict = { dict = true, empty = true },
}
local good = { Integer = 1, Float = 1, String = 'zz', Boolean = false, Array = {}, Dict = vim.empty_dict(), Object = 1, Buffer = 0, Window = 0, Tabpage = 0 }
local function each_error(name, f, ...)
  local args, n = { ... }, select('#', ...)
  local ok, err = pcall(f, ...)
  put(name, 'pcall', ok, ok and '' or type(err), ok and '' or err)
  if ok then return end
  put(name, 'lua', pcall(function() local x = f(unpack(args, 1, n)) return x end))
  put(name, 'trace', xpcall(f, debug.traceback, ...))
end

for _, f in ipairs(vim.fn.api_info().functions) do
  local call = vim.api[f.name]
  if call and not f.name:find('^nvim__') and not f.name:find('^nvim_ui_') then
    local args, n = {}, #f.parameters
    for i, p in ipairs(f.parameters) do
      args[i] = good[p[1]]
      if args[i] == nil then args[i] = p[1]:find('^ArrayOf') and {} or p[1]:find('^Dict') and vim.empty_dict() or 0 end
    end
    if n > 0 then each_error(f.name .. ' few', call, unpack(args, 1, n - 1)) end
    each_error(f.name .. ' many', call, unpack(vim.list_extend(vim.list_slice(args), { 1 }), 1, n + 1))
    for i, p in ipairs(f.parameters) do
      local kind = p[1]:find('^ArrayOf') and 'Array' or p[1]:find('^Dict') and 'Dict' or p[1]
      for _, w in ipairs(wrong) do
        if kind ~= 'Object' and kind ~= 'LuaRef' and not (takes[kind] or {})[w[1]] then
          local bad = vim.deepcopy(args)
          bad[i] = w[2]
          each_error(('%s %d %s %s'):format(f.name, i, p[1], w[1]), call, unpack(bad, 1, n))
        end
      end
    end
  end
end

for name in vim.gsplit(vim.env.CALLS, '\n') do
  local f = assert(loadstring('local x = ' .. name .. ' return x', 'call')) -- no tail call: it has no place
  each_error(name, f)
end

local later = vim.split(vim.env.LATER, '\n')
local function shown(how, name)
  put(how, name, vim.v.errmsg, vim.fn.execute('messages'))
  vim.v.errmsg = ''
  vim.cmd('messages clear')
end
vim.cmd('messages clear')
vim.v.errmsg = ''
for _, name in ipairs(later) do
  local f = assert(loadstring(name, 'later'))
  local done = false
  vim.schedule(function() done = true; f() end)
  vim.wait(1000, function() return done end, 1)
  shown('schedule', name)
  done = false
  vim.defer_fn(function() done = true; f() end, 0)
  vim.wait(1000, function() return done end, 1)
  shown('timer', name)
  done = false
  local timer = assert(vim.uv.new_timer())
  timer:start(0, 0, function() timer:close() done = true f() end)
  vim.wait(1000, function() return done end, 1)
  vim.wait(5)
  shown('fast', name)
  vim.api.nvim_create_autocmd('User', { pattern = 'Later', once = true, callback = function() f() end })
  put('doautocmd', pcall(vim.cmd, 'doautocmd User Later'))
  shown('autocmd', name)
  vim.api.nvim_create_autocmd('User', { pattern = 'Later', once = true, callback = function() f() end })
  vim.cmd('silent! doautocmd User Later')
  shown('silent autocmd', name)
  vim.keymap.set('n', 'Q', function() f() end)
  put('normal', pcall(vim.cmd, 'normal Q'))
  shown('mapping', name)
  put('feedkeys', pcall(vim.api.nvim_feedkeys, 'Q', 'x', false))
  shown('feedkeys', name)
  put('cmd', pcall(vim.cmd, 'lua ' .. name))
  shown(':lua', name)
  vim.cmd('silent! lua ' .. name)
  shown(':silent! lua', name)
  put('exec2', pcall(vim.api.nvim_exec2, 'lua ' .. name, { output = true }))
  put('exec_lua', pcall(vim.api.nvim_exec_lua, name, {}))
  _G.Later = f
  put('luaeval', pcall(vim.fn.luaeval, 'Later()'))
  put('v:lua', pcall(vim.api.nvim_eval, 'v:lua.Later()'))
  shown('eval', name)
  vim.cmd('try | exe ' .. vim.fn.string('lua ' .. name) .. ' | catch | let g:caught = v:exception | endtry')
  put('try', name, vim.g.caught)
end
put('end')
out:close()
"""
CALLS = r"""
vim.api.nvim_buf_get_name(99)
vim.api.nvim_win_get_cursor(99)
vim.api.nvim_tabpage_get_win(99)
vim.api.nvim_buf_set_lines(0, 5, 9, true, {})
vim.api.nvim_buf_set_lines(0, 0, 1, true, {1})
vim.api.nvim_buf_set_lines(0, 0, 1, true, {'a\nb'})
vim.api.nvim_buf_set_text(0, 9, 9, 9, 9, {'x'})
vim.api.nvim_win_set_cursor(0, {99, 0})
vim.api.nvim_win_set_cursor(0, {1})
vim.api.nvim_open_win(0, false, {zz = 1})
vim.api.nvim_open_win(0, false, {relative = 'zz', row = 0, col = 0, width = 1, height = 1})
vim.api.nvim_open_win(0, false, {relative = 'editor', row = 0, col = 0, width = 'a', height = 1})
vim.api.nvim_create_autocmd('Nope', {})
vim.api.nvim_create_autocmd('User', {callback = 1})
vim.api.nvim_create_autocmd('User', {})
vim.api.nvim_del_autocmd(9999)
vim.api.nvim_get_option_value('nope', {})
vim.api.nvim_get_option_value('ts', {scope = 'zz'})
vim.api.nvim_set_option_value('ts', 'x', {})
vim.api.nvim_set_option_value('ts', -1, {})
vim.api.nvim_get_var('nope')
vim.api.nvim_del_var('n\255\1ope')
vim.api.nvim_eval('nope')
vim.api.nvim_eval('1 +')
vim.api.nvim_command('let y = nope')
vim.api.nvim_command('nosuch')
vim.api.nvim_exec2('let y = nope\nlet z = 1', {})
vim.api.nvim_exec2('throw "a\nb"', {})
vim.api.nvim_call_function('nope', {})
vim.api.nvim_call_function('strlen', {})
vim.api.nvim_exec_lua('error("x")', {})
vim.api.nvim_exec_lua('error({})', {})
vim.api.nvim_exec_lua('x x', {})
vim.api.nvim_set_hl(0, 'A', {fg = 'nocolor'})
vim.api.nvim_set_hl(0, 'A', {zz = 1})
vim.api.nvim_set_keymap('zz', 'a', 'b', {})
vim.api.nvim_set_keymap('n', 'a', 'b', {zz = true})
vim.api.nvim_set_keymap('n', 'a', 'b', {silent = 'a'})
vim.api.nvim_del_keymap('n', 'zzz')
vim.api.nvim_create_user_command('lower', '', {})
vim.api.nvim_create_user_command('Up', '', {nargs = 'x'})
vim.api.nvim_buf_set_extmark(0, 99, 0, 0, {})
vim.api.nvim_buf_set_extmark(0, vim.api.nvim_create_namespace('x'), 99, 0, {})
vim.api.nvim_buf_set_extmark(0, vim.api.nvim_create_namespace('x'), 0, 0, {virt_text = 1})
vim.api.nvim_buf_set_extmark(0, vim.api.nvim_create_namespace('x'), 0, 0, {virt_text = {{1}}})
vim.api.nvim_echo({{1}}, true, {})
vim.api.nvim_echo({'a'}, true, {})
vim.api.nvim_paste('a', true, 9)
vim.api.nvim_put({'a'}, 'zz', true, true)
vim.api.nvim_cmd({cmd = 'nosuch'}, {})
vim.api.nvim_cmd({}, {})
vim.api.nvim_parse_cmd('nosuch', {})
vim.api.nvim_buf_get_mark(0, 'zz')
vim.api.nvim_nope()
vim.cmd('nope')
vim.cmd.nope()
vim.cmd('let y = nope')
vim.fn.nope()
vim.fn.len(1.5)
vim.fn.setline(print, 1)
vim.fn['1x']()
vim.call('nope')
vim.json.decode('{')
vim.json.decode('[1,]')
vim.json.decode('[1] 2')
vim.json.decode('"\1"')
vim.json.decode('"\\q"')
vim.json.decode('')
vim.json.decode()
vim.json.decode({})
vim.json.decode('1', 2)
vim.json.decode('1', {luanil = 1})
vim.json.decode('1', {}, 1)
vim.json.decode(('['):rep(2000))
vim.json.encode(print)
vim.json.encode({[1.5] = 1, a = 2})
vim.json.encode({[{}] = 1})
vim.json.encode(0/0)
vim.json.encode(1, 2)
vim.json.encode({}, {indent = 1})
vim.json.encode({}, {indent = 'a', sort_keys = 1})
vim.json.encode((function() local t = {} t[1] = t return t end)())
vim.mpack.encode(print)
vim.mpack.encode({1, {a = print}})
vim.mpack.encode(coroutine.create(print))
vim.mpack.encode()
vim.mpack.encode(1, 2)
#vim.mpack.encode((function() local t = {} for _ = 1, 40 do t = {t} end return t end)())
vim.mpack.decode('\193')
vim.mpack.decode('\146\1')
vim.mpack.decode('\1\1')
vim.mpack.decode('')
vim.mpack.decode(('\145'):rep(100))
vim.mpack.decode({})
vim.mpack.Packer({ext = {[getmetatable('')] = print}}):nope()
vim.mpack.Packer()(print)
vim.mpack.Packer({ext = {[_G.M] = function() return 200, 'x' end}})(setmetatable({}, _G.M))
vim.mpack.Packer({ext = {[_G.M] = function() return 1, {} end}})(setmetatable({}, _G.M))
vim.mpack.Packer({ext = {[_G.M] = function() error('mine') end}})(setmetatable({}, _G.M))
(function() local p = vim.mpack.Packer() pcall(p, print) return p(1) end)()
(function() local u = vim.mpack.Unpacker() pcall(u, '\193') return u('\1') end)()
vim.mpack.Unpacker()('\1', 0)
vim.mpack.Unpacker()('\1', 1.5)
vim.mpack.Unpacker()('\1', 9)
vim.diff('a')
vim.diff('a', 1.5, {ctxlen = 'a'})
vim.diff('a', 'b', 1)
vim.diff('a', 'b', {algorithm = 'x'})
vim.diff('a', 'b', {algorithm = 1})
vim.diff('a', 'b', {result_type = 'x'})
vim.diff('a', 'b', {ctxlen = 'x'})
vim.diff('a', 'b', {zz = 1})
vim.diff('a', 'b', {on_hunk = function() error('mine') end})
vim.diff('a', 'b', {on_hunk = 1})
vim._ts_add_language_from_object('/nope.so', 'x')
vim._ts_add_language_from_object('/usr/lib/libSystem.B.dylib', 'x')
vim._ts_add_language_from_object('/usr/lib/libSystem.B.dylib', 'x', 'yy')
vim._ts_add_language_from_object('/nope.so')
vim._ts_add_language_from_object({}, 'x')
vim._ts_inspect_language('zz')
vim._ts_inspect_language('z\0z')
vim._create_ts_parser('zz')
vim._ts_parse_query('zz', '(')
vim.treesitter.query.parse('lua', '(')
vim.treesitter.query.parse('lua', '(nope)')
_G.tree:edit()
_G.tree:edit(1, 2, 3, 4, 5, 6, 7, 8, 'a')
_G.tree:edit(-1, 2, 3, 4, 5, 6, 7, 8, 9)
_G.tree.edit(1)
_G.tree:root():child('a')
_G.tree:root():child(1.5, 2)
_G.tree:root():descendant_for_range(1)
_G.tree:root():equal(1)
_G.tree:root():nope()
_G.tree:root():field()
_G.tree:root():field(print)
_G.tree:included_ranges(1)
_G.parser:parse()
_G.parser:parse(nil, print)
_G.parser:parse(nil, 99)
_G.parser:parse(nil, 'x', 1)
_G.parser:set_included_ranges()
_G.parser:set_included_ranges(1)
_G.parser:set_included_ranges({1})
_G.parser:set_included_ranges({{1, 2}})
_G.parser:set_included_ranges({{'a', 2, 3, 4, 5, 6}})
_G.parser:_set_logger(1, 2, 3)
_G.query.inspect(1)
_G.query:_rawiter()
_G.query:nope()
vim._create_ts_querycursor()
vim._create_ts_querycursor(_G.tree:root())
vim._create_ts_querycursor(_G.tree:root(), _G.query, {start_row = 'a'})
vim._create_ts_querycursor(_G.tree:root(), _G.query, 1)
vim.schedule(1)
vim.schedule()
vim.wait(-1)
vim.wait('x')
vim.wait(1, 1)
vim.wait(1, nil, -1)
vim.wait(1, nil, 'a')
vim.regex('\\(')
vim.regex({})
vim.regex('a'):match_line()
vim.regex('a'):match_line(99, 0)
vim.regex('a'):match_line(0, 99)
vim.regex('a'):match_line(0, 0, 9)
vim.regex('a'):match_line(0, 0, 0, -9)
vim.regex('a').match_str(1, 'a')
vim._foldupdate(99, 0, 1)
vim._foldupdate(0, -1, 1)
vim._foldupdate(0, 1, -1)
vim._getvar('zz', 0, 'a')
vim._setvar('v', 0, 'hlsearch', {})
vim._setvar('v', 0, 'errors', 1)
vim._setvar('g', 0, 'x', print)
vim._setvar('b', 99, 'x', 1)
vim.base64.decode('*')
vim.base64.encode(1)
vim.stricmp('a')
vim.spell.check(1)
vim.rpcrequest(99, 'x')
vim.rpcnotify(99, 'x')
vim.rpcrequest('a', 'x')
vim.str_utfindex('a', 'utf-8', 9)
vim.str_byteindex('a', 'utf-8', 9)
vim.str_utf_pos({})
vim.str_utf_start('a', 9)
vim.iconv(1)
vim.lpeg.match(1)
vim.lpeg.P({})
vim.lpeg.P({'a'})
vim.glob.to_lpeg('{')
vim.ui_attach(1, {}, 1)
vim.ui_attach(1, {zz = true}, print)
vim.ui_attach('a', {}, print)
vim.ui_attach(1, 1, print)
vim.ui_attach(1, {}, print)
vim.ui_detach('a')
vim.uv.timer_start(1)
vim.uv.fs_open(1)
vim.uv.new_timer():start(1)
vim.g(1)
(function() vim.g[print] = 1 end)()
(function() vim.b[99].x = 1 end)()
(function() vim.v.count = 1 end)()
(function() vim.v.nope = 1 end)()
(function() vim.o.nope = 1 end)()
(function() vim.bo[99].ts = 1 end)()
vim.o.nope
vim.wo[99].wrap
error({})
error('mine', 0)
error('mine', 2)
error()
"""
LATER = r"""
vim.api.nvim_buf_get_name(99)
vim.api.nvim_buf_get_name('a')
vim.api.nvim_command('let y = nope')
vim.cmd('nope')
vim.fn.nope()
vim.json.decode('{')
vim.mpack.encode(print)
vim.mpack.decode('\193')
vim.diff('a', 'b', {algorithm = 'x'})
vim._ts_inspect_language('zz')
vim.schedule(1)
error('mine')
error({})
error(setmetatable({}, {__tostring = function() return 'told' end}))
error('two\nlines')
error()
"""


def results(binary: Path, home: Path) -> list[str]:
    home.mkdir()
    (home / "case.lua").write_text("_G.M = {}\n" + SCRIPT)
    # A tail call of a chunk with a short name: no path of this directory is in a message, where it would be cut.
    (home / "run.lua").write_text("return assert(loadstring(io.open('case.lua'):read('*a'), '=case'))()")
    # rvim ships no parsers: both load the oracle's.
    names = {"RESULT": home / "result", "PARSER": ORACLE.parents[1] / "lib/nvim/parser/lua.so", "CALLS": CALLS.strip(), "LATER": LATER.strip()}
    env = editor_env(binary, str(home)) | {name: str(value) for name, value in names.items()}
    argv = [str(binary), "--clean", "-u", "NONE", "--headless", "-i", "NONE", "-n", "-S", str(home / "run.lua"), "+qall!"]
    done = subprocess.run(argv, env=env, cwd=home, stdin=subprocess.DEVNULL, capture_output=True, text=True, errors="replace", timeout=300)
    text = (home / "result").read_text(errors="backslashreplace") if (home / "result").exists() else ""
    if not text.endswith("end\n"):
        raise SystemExit(f"FAIL: {binary} did not finish (exit {done.returncode}) after {text[-300:]!r}: {done.stderr[-2000:]}")
    shown = re.sub("0x[0-9a-f]+", "ADDR", done.stderr.replace("\r", "")).split("\n")
    runtime = re.compile(r"\S*?/runtime/|\S*?share/r?n?vim/runtime/")
    return [runtime.sub("RUNTIME/", line.replace(str(home), "HOME")) for line in text.splitlines() + shown]


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    with tempfile.TemporaryDirectory(prefix="lua-error-") as home:
        # One length of the path for both: a message is cut to the width of the screen.
        want, got = (results(b, Path(home).resolve() / n) for n, b in (("nvim", ORACLE), ("rvim", binary)))
    different = [(w, g) for w, g in zip(want, got) if w != g]
    for w, g in different[: int(os.environ.get("SHOW", 20))]:
        print(f"nvim: {w}\nrvim: {g}")
    failed = bool(different) or len(want) != len(got) or len(want) < 9000
    print(f"FAIL ({len(different)} of {len(want)}, {len(got)} lines)" if failed else f"PASS ({len(want)} lines)")
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
