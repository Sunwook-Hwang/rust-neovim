#!/usr/bin/env python3
"""The calls between the editor and Lua, as in nvim.

print() and its errors, vim.wait() with each kind of timeout and interval, vim.schedule() from a mode
that forbids changes, vim.call() and vim.rpcrequest() with values that fail, v:lua and luaeval(),
:luado, :luafile, a Lua function as user command, on_key(), os.getenv(), and the starts of the editor
that run Lua: -l, --version, --startuptime, an exrc file and code from stdin. Each probe runs in both
editors; messages, errors, exit codes and results must be equal.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, oracle_path, same_directory

# Each is the body of a function; what it returns or raises is compared, and what it shows.
PROBES = [
    # print()
    "print()", "print(1, 1.5, nil, true, 'a', '')", "print('a\\0b', 'c\\nd')", "print(('x'):rep(3000):len(), ('y'):rep(300))",
    "print(setmetatable({}, { __tostring = function() return 'own' end }))",
    "print(1, setmetatable({}, { __tostring = function() error('bad') end }))",
    "print(setmetatable({}, { __tostring = function() error({}) end }))",
    "print('a', setmetatable({}, { __tostring = function() return {} end }))",
    "print(setmetatable({}, { __tostring = function() return 7 end }))",
    "print(setmetatable({}, { __tostring = function() print('in') return 'out' end }), 'end')",
    "local old = tostring; tostring = function(v) return '<' .. old(v) .. '>' end; print(1, 'a'); tostring = old",
    "local old = tostring; tostring = nil; local r = { pcall(print, 1) }; tostring = old; return r",
    "local t = {}; for i = 1, 300 do t[i] = i end; print(unpack(t))",
    # vim.wait()
    "return { vim.wait(0) }", "return { vim.wait(5) }", "return { vim.wait(0, function() return true end) }",
    "return { vim.wait(5, function() return false end) }", "return { vim.wait(5, function() return true, 1, 'b' end) }",
    "return { vim.wait(50, function() error('bad') end) }", "return { vim.wait(50, function() error({ a = 1 }) end) }",
    "return { vim.wait(-1) }", "return { vim.wait('x') }", "return { vim.wait(5, 1) }", "return { vim.wait(5, nil, -1) }",
    "return { vim.wait(5, setmetatable({}, { __call = function() return 'c' end })) }", "return { vim.wait(5, {}) }",
    "return { vim.wait(5, function() end, 0) }", "return { vim.wait(5, function() end, 'x') }",
    "local n = 0; vim.defer_fn(function() n = 1 end, 10); return { vim.wait(20000, function() return n == 1 end, 10000) }",
    "local n = 0; vim.defer_fn(function() n = 1 end, 10); return { vim.wait(20000, function() return n == 1 end, 0) }",
    "local at = vim.uv.now() + 60; return { vim.wait(20000, function() return vim.uv.now() >= at end, 10) }",
    "local n = 0; local r = { vim.wait(math.huge, function() n = n + 1; return n > 3 end, 1) }; return { r, n }",
    "local n = 0; vim.schedule(function() n = 1 end); return { vim.wait(5, function() return n == 1 end, 1, true), n }",
    "local n = 0; vim.schedule(function() n = 1 end); return { vim.wait(2000, function() return n == 1 end, 1, false), n }",
    "local r; local t = vim.uv.new_timer(); t:start(0, 0, function() r = { pcall(vim.wait, 1) }; t:close() end); vim.wait(2000, function() return r end); return r",
    # scheduled calls
    "vim.schedule(function() error('late') end); vim.wait(20)", "vim.schedule(function() error({}) end); vim.wait(20)",
    "vim.schedule(function() vim.api.nvim_buf_set_lines(0, 0, -1, true, { 'new' }) end); vim.wait(20); return vim.fn.getline(1)",
    "return { pcall(vim.schedule, 1) }", "return { pcall(vim.schedule) }",
    "local t = vim.uv.new_timer(); t:start(0, 0, function() print('fast', 1); t:close() end); vim.wait(50)",
    "local t = vim.uv.new_timer(); t:start(0, 0, function() t:close(); error('in timer') end); vim.wait(50)",
    "local r; local t = vim.uv.new_timer(); t:start(0, 0, function() r = { pcall(vim.fn.line, '.') }; t:close() end); vim.wait(2000, function() return r end); return r",
    # vim.call()
    "return { vim.call('strlen', 'abc'), vim.call('abs', -1.5), vim.fn.getcwd() ~= '' }", "return vim.call('nosuch', 1)",
    "return vim.call('strlen')", "return vim.call('strlen', 1, 2)", "return vim.call('strlen', {})", "return vim.call()",
    "return vim.call('strlen', function() end)", "return vim.call('len', { 1, coroutine.create(print) })",
    "return vim.call('add', { 1 }, vim.NIL)", "return vim.call('F', unpack({ 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21 }))",
    "vim.cmd('func! F(...)\\nreturn [a:000, a:firstline, a:lastline]\\nendfunc'); vim.fn.setline(1, { 'a', 'b' }); vim.cmd('2'); return vim.call('F', 1, 'a')",
    "vim.cmd('func! T()\\nthrow \"up\"\\nendfunc'); return vim.fn.T()", "return vim.call('execute', 'throw \"x\"')",
    # channels
    "return vim.rpcrequest(9, 'x')", "return vim.rpcnotify(9, 'x')", "return vim.rpcnotify(0, 'x', 1)", "return vim.rpcrequest(1)",
    "return vim.rpcrequest('a', 'x')", "return vim.rpcnotify(0, 'x', function() end, coroutine.create(print))",
    "local c = vim.fn.jobstart({ vim.v.progpath, '--clean', '--embed', '--headless' }, { rpc = true }); local r = { vim.rpcrequest(c, 'nvim_eval', '[1, \"a\", {\"b\": 2}]'), { pcall(vim.rpcrequest, c, 'nvim_eval', 'nosuch') }, vim.rpcnotify(c, 'nvim_eval', '1') }; vim.fn.jobstop(c); return r",
    # Vimscript to Lua
    "return vim.fn.luaeval('_A[1] + 1', { 2 })", "return vim.fn.luaeval('error(\"x\")')", "return vim.fn.luaeval('1 +')", "return vim.fn.luaeval('nil, 2')",
    "return vim.fn.luaeval('function() return 1 end')()", "function _G.f1(...) return { ... } end; return vim.fn.eval('v:lua.f1(1, \"a\", v:null)')",
    "return vim.fn.eval('v:lua.nosuch()')", "return vim.fn.eval('v:lua.vim.fn.abs(-2)')", "_G.f2 = function() error('in f2') end; return vim.fn.eval('v:lua.f2()')",
    "return vim.fn.eval(\"v:lua.require'vim.uri'.uri_from_fname('/a')\")", "return { vim.fn.exists('*v:lua.print'), vim.fn.exists('*v:lua.nosuch'), vim.fn.exists('*v:lua.vim.api.nvim_eval') }",
    "return vim.fn.map({ 1, 2 }, function(k, v) return k + v end)", "return vim.fn.map({ 1 }, function() error('in map') end)",
    "local d = { f = function(a) return a end }; vim.g.d = nil; return vim.fn.call(d.f, { 4 })",
    "return vim.fn.sort({ 3, 1, 2 }, setmetatable({}, { __call = function(_, a, b) return a - b end }))",
    # commands
    "vim.fn.setline(1, { 'a', 'b\\0c', 'd' }); vim.cmd('%luado return line .. linenr'); return vim.fn.getline(1, '$')",
    "vim.fn.setline(1, { 'a', 'b' }); vim.cmd('luado return linenr == 1 and \"x\\\\0y\" or nil'); return vim.fn.getline(1, '$')",
    "vim.fn.setline(1, { 'a', 'b' }); vim.cmd('%luado error(line)')", "vim.fn.setline(1, 'a'); vim.cmd('luado return {}')", "vim.cmd('luado return 1 +')",
    "vim.fn.setline(1, { 'a', 'b', 'c' }); vim.cmd('%luado vim.cmd(\"silent 2,$d\")'); return vim.fn.getline(1, '$')",
    "vim.cmd('luafile ok.lua'); return vim.g.ok", "vim.cmd('luafile bad.lua')", "vim.cmd('luafile raises.lua')", "vim.cmd('luafile nosuch.lua')",
    "vim.cmd('source ok.lua'); return vim.g.ok", "vim.cmd('source bad.lua')", "vim.cmd('source raises.lua')",
    "vim.fn.setline(1, { 'vim.g.a = 1', 'error(\"line two\")' }); vim.cmd('noautocmd set filetype=lua'); vim.cmd('source')",
    "vim.fn.setline(1, { 'vim.g.a = 5', 'x' }); vim.cmd('noautocmd set filetype=lua'); vim.cmd('1source'); return vim.g.a",
    "local got; vim.api.nvim_create_user_command('U', function(a) got = a end, { nargs = '*', bang = true, range = true, register = true }); vim.cmd('silent! 1U! a a\\\\ b  c\\\\\\\\ d'); return got",
    "local got; vim.api.nvim_create_user_command('U', function(a) got = a end, { nargs = '*', count = 7 }); vim.cmd('keepalt vertical 3U'); return got",
    "vim.api.nvim_create_user_command('U', function() error('in U') end, {}); vim.cmd('U')",
    "local got; vim.api.nvim_create_user_command('U', function(a) got = a end, { nargs = 1 }); vim.cmd('tab U  x y '); return { got.args, got.fargs, got.mods, got.smods.tab }",
    # keys and the environment
    "local k = {}; local n = vim.on_key(function(a, b) k[#k + 1] = { a, b } end); vim.api.nvim_feedkeys(vim.keycode('ia<Esc>x<F2>'), 'xt', false); vim.on_key(nil, n); return k",
    "local n = vim.on_key(function(_, b) if b == 'x' then return '' end end); vim.api.nvim_feedkeys('iaxb', 'xt', false); vim.on_key(nil, n); return vim.fn.getline(1)",
    "vim.on_key(function() error('in key') end); vim.api.nvim_feedkeys('l', 'xt', false)",
    "vim.env.A_NEW = 'v'; return { os.getenv('A_NEW'), os.getenv('NOT_THERE') == nil, os.getenv('EMPTY'), pcall(os.getenv) }",
    # script contexts
    "vim.cmd('source context.lua'); vim.cmd('verbose map zq | verbose set shiftwidth? | verbose command Ctx | verbose autocmd User Ctx | verbose highlight Ctx')",
    "return { tostring(vim.NIL), tostring(vim.empty_dict()), pcall(function() return vim.NIL.x end) }",
    "return { pcall(vim.in_fast_event), vim.api.nvim__id({ 1, { 2 }, vim.empty_dict(), a = nil }) }",
]
FILES = {
    "ok.lua": "vim.g.ok = 'done'\n", "bad.lua": "local x = = 1\n", "raises.lua": "local x = 1\nerror('raised')\n",
    "context.lua": "vim.keymap.set('n', 'zq', 'x')\nvim.o.shiftwidth = 3\nvim.api.nvim_create_user_command('Ctx', 'echo 1', {})\n"
    "vim.api.nvim_create_autocmd('User', { pattern = 'Ctx', command = 'echo 2' })\nvim.api.nvim_set_hl(0, 'Ctx', { bold = true })\n",
    "args.lua": "print(vim.inspect(arg), #arg, select('#', ...), ...)\nio.write('w\\n')\nif arg[1] == 'e' then error('failed') end\nif arg[1] == 'q' then os.exit(5) end\n",
    "exrc/.nvim.lua": "print('exrc runs')\nerror('from exrc')\n",
    "config/nvim/init.lua": "vim.secure.trust({ action = 'allow', path = '.nvim.lua' })\nvim.o.exrc = true\n",
}
# The arguments after the editor's own, stdin, and the directory it starts in.
STARTS = [
    (["-l", "args.lua"], "", "."), (["-l", "args.lua", "a", "-b", "--", "c"], "", "."), (["-l", "args.lua", "e"], "", "."),
    (["-l", "args.lua", "q"], "", "."), (["-l", "bad.lua"], "", "."), (["-l", "nosuch.lua"], "", "."), (["-l", "-"], "print(1, arg[0])\n", "."),
    (["-l", "-"], "x = = 1\n", "."), (["-l"], "", "."), (["--clean", "--headless", "+lua print(#arg, arg[0])", "+qa"], "", "."),
    (["--clean", "--headless", "-l", "args.lua", "z"], "", "."), (["--clean", "--headless", "+luafile -", "+qa"], "print('stdin')\n", "."),
    (["--clean", "--headless", "+set exrc?", "--cmd", "set exrc", "+qa"], "", "exrc"), (["--headless", "-i", "NONE", "+qa"], "", "exrc"),
    (["--clean", "--headless", "-S", "raises.lua", "+qa"], "", "."), (["--clean", "--headless", "+lua error('x')", "+qa"], "", "."),
]
CASE = r"""
local out = {}
local function plain(v)
  if type(v) == 'function' or type(v) == 'thread' or type(v) == 'userdata' then return type(v) end
  if type(v) ~= 'table' then return type(v) == 'string' and v or tostring(v) end
  local t = {}
  for k, x in pairs(v) do t[tostring(k)] = plain(x) end
  return t
end
local code = loadstring(PROBE, '=probe')
vim.cmd('messages clear')
local result = { pcall(code) }
vim.wait(1)
out.result = plain(result)
out.shown = vim.api.nvim_exec2('messages', { output = true }).output
out.errmsg = vim.v.errmsg
out.top = vim.api.nvim_eval('v:lua.vim.in_fast_event()')
io.stdout:write('\n@@' .. vim.json.encode(vim.fn.map({ vim.inspect(out) }, 'strtrans(v:val)')) .. '\n')
"""


def cleaned(text: str, home: Path, binary: str) -> str:
    text = text.replace(str(home), "HOME").replace(str(Path(binary).resolve()), "EDITOR").replace(binary, "EDITOR")
    text = re.sub(r"0x[0-9a-f]+", "ADDR", text)
    return re.sub(r"\b(rvim|rvi|nvim)( -l)?(: | -h)", r"EDITOR\3", text)


def run(binary: str) -> dict[str, object]:
    found: dict[str, object] = {}
    with same_directory() as home:
        for name, text in FILES.items():
            (home / name).parent.mkdir(parents=True, exist_ok=True)
            (home / name).write_text(text)
        env = editor_env(binary, home, EMPTY="", NVIM_LOG_FILE="", XDG_CONFIG_HOME=str(home / "config"))

        def start(args: list[str], stdin: str, cwd: Path) -> subprocess.CompletedProcess:
            return subprocess.run([binary, *args], cwd=cwd, env=env, input=stdin, capture_output=True, text=True, errors="replace", timeout=60)

        for number, probe in enumerate(PROBES):
            case = home / f"case{number}.lua"
            case.write_text(f"local PROBE = [==[{probe}]==]\n{CASE}")
            done = start(["--clean", "--headless", "-n", "-i", "NONE", "-S", str(case), "+qa!"], "", home)
            marked = [line for line in done.stdout.splitlines() if line.startswith("@@")]
            shown = json.loads(marked[0][2:])[0] if marked else "no result"
            found[probe] = [done.returncode, cleaned(shown, home, binary), cleaned(done.stderr, home, binary)]
        for args, stdin, cwd in STARTS:
            done = start(args, stdin, home / cwd)
            found[f"start {args} < {stdin!r}"] = [done.returncode, cleaned(done.stdout, home, binary), cleaned(done.stderr, home, binary)]
        log = home / "startup.log"
        start(["--clean", "--headless", "--startuptime", str(log), "+lua require('vim.uri'); pcall(require, 'nosuch')", "+qa"], "", home)
        names = re.findall(r"require\('([^']*)'\)", log.read_text())
        found["--startuptime"] = ["vim.uri" in names, "nosuch" in names]
        first = start(["--version"], "", home)
        found["--version"] = [first.returncode, re.findall(r"^LuaJIT .*$", first.stdout, re.MULTILINE) != []]
    return found


def main() -> int:
    binary = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    ours, theirs = run(binary), run(str(oracle_path()))
    failed = [name for name in theirs if ours[name] != theirs[name]]
    for name in failed:
        print(f"FAIL {name}\n  nvim: {theirs[name]}\n  rvim: {ours[name]}")
    print(f"{'FAIL' if failed else 'PASS'} lua_host_calls_parity: {len(theirs) - len(failed)} of {len(theirs)} equal")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
