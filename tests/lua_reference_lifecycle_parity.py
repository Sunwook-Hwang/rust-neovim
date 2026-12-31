"""Lua functions and values that the editor keeps act as in nvim 0.12.6.

Callbacks that remove, replace or free themselves while they run, callbacks that raise, the values
that callbacks and chunks return, and Lua tables that become API values: nested, empty, mixed, too
deep, or with a function where none may be. The order, the values and the error texts are compared.

Usage: lua_reference_lifecycle_parity.py [rvi-binary]
"""

from __future__ import annotations

import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = r"""
local api, out = vim.api, assert(io.open(vim.env.PARITY_OUT, 'w'))
out:setvbuf('no')
local function say(name, ...)
  local line = { name }
  for i = 1, select('#', ...) do
    line[#line + 1] = vim.inspect((select(i, ...)), { newline = ' ', indent = '' })
  end
  out:write((table.concat(line, ' | '):gsub('<function %d+>', '<function>'):gsub('\n', '\\n')), '\n')
end
local function try(name, f, ...) say(name, pcall(f, ...)) end
local function collect() collectgarbage() collectgarbage() end
local function messages()
  local text = vim.fn.execute('messages')
  vim.cmd 'messages clear'
  return text
end
local ns, group = api.nvim_create_namespace('one'), api.nvim_create_augroup('one', {})
local buf = api.nvim_get_current_buf()
-- a function whose upvalue tells when it is collected
local function tracked(name, f)
  local mark = newproxy(true)
  getmetatable(mark).__gc = function() say(name .. ' is freed') end
  return function(...) return f(mark, ...) end
end

-- autocommands
local id
id = api.nvim_create_autocmd('User', { group = group, pattern = 'A', callback = tracked('autocmd', function(mark)
  api.nvim_del_autocmd(id)
  collect()
  say('autocmd runs on', mark ~= nil)
end) })
api.nvim_exec_autocmds('User', { pattern = 'A' })
collect()
try('autocmd once more', api.nvim_exec_autocmds, 'User', { pattern = 'A' })
for _, value in ipairs { true, false, 1, 'x', { 1 } } do
  local n = 0
  api.nvim_create_autocmd('User', { group = group, pattern = 'R', callback = function() n = n + 1 return value end })
  api.nvim_exec_autocmds('User', { pattern = 'R' })
  api.nvim_exec_autocmds('User', { pattern = 'R' })
  say('autocmd returns', value, n)
  api.nvim_clear_autocmds({ group = group })
end
api.nvim_create_autocmd('User', { group = group, pattern = 'E', callback = function(event)
  event.id = 0
  say('event', event)
  error('from autocmd')
end })
try('autocmd raises', api.nvim_exec_autocmds, 'User', { pattern = 'E', data = { a = { 1, {} }, b = vim.NIL } })
api.nvim_create_autocmd('User', { group = group, pattern = 'S', callback = function() error({ code = 2 }) end })
try('autocmd raises a table', api.nvim_exec_autocmds, 'User', { pattern = 'S' })

-- user commands
api.nvim_create_user_command('Own', tracked('command', function(mark, o)
  api.nvim_del_user_command('Own')
  collect()
  say('command runs on', mark ~= nil, o.args)
end), { nargs = '*', complete = function() return { 'aa', 'ab' } end, preview = function() return 0 end })
say('complete', vim.fn.getcompletion('Own a', 'cmdline'))
vim.cmd 'Own x y'
collect()
api.nvim_create_user_command('Twice', tracked('old command', function() end), {})
api.nvim_create_user_command('Twice', function() end, {})
collect()
api.nvim_create_user_command('Bad', function() end, { nargs = '*', complete = function() error('from complete') end })
try('complete raises', vim.fn.getcompletion, 'Bad a', 'cmdline')
try('command refused', api.nvim_create_user_command, 'low', tracked('refused command', function() end), {})
collect()

-- mappings
vim.keymap.set('n', 'q', tracked('mapping', function(mark)
  vim.keymap.del('n', 'q')
  collect()
  say('mapping runs on', mark ~= nil)
end))
api.nvim_feedkeys('q', 'x', false)
collect()
for _, value in ipairs { 'ix', '', 3, false, { 'a' } } do
  vim.keymap.set('n', 'Q', function() return value end, { expr = true })
  local ok, err = pcall(api.nvim_feedkeys, api.nvim_replace_termcodes('Q<Esc>', true, true, true), 'x', false)
  say('expr mapping', value, ok, err, api.nvim_get_current_line(), messages())
end
vim.keymap.set('n', 'Q', function() error('from mapping') end, { expr = true })
try('mapping raises', api.nvim_feedkeys, 'Q', 'x', false)
say('messages', messages())
vim.keymap.set('n', 'Q', tracked('old mapping', function() end))
vim.keymap.set('n', 'Q', '<Nop>')
collect()

-- listeners of a buffer
local n = 0
local function listener(result)
  return tracked('listener', function(mark, ...)
    n = n + 1
    say('listener', ...)
    return result
  end)
end
api.nvim_buf_attach(buf, false, { on_lines = listener(false), on_bytes = listener(true) })
api.nvim_buf_attach(buf, false, { on_lines = listener(1), on_detach = listener(), on_reload = listener(), on_changedtick = listener(true) })
api.nvim_buf_set_lines(buf, 0, -1, true, { 'a', 'b' })
collect()
api.nvim_buf_set_text(buf, 0, 0, 0, 1, { 'x', 'y' })
api.nvim_buf_attach(buf, false, { on_lines = function() error('from listener') end })
try('listener raises', api.nvim_buf_set_lines, buf, 0, 1, true, { 'c' })
say('messages', messages())
local other = api.nvim_create_buf(false, true)
api.nvim_buf_attach(other, false, { on_detach = tracked('detach', function(mark, ...) say('detach', ...) end) })
api.nvim_buf_delete(other, { force = true })
collect()

-- decoration providers
local calls = {}
local function provider(name, f)
  return tracked(name, function(mark, ...)
    if not calls[name] then calls[name] = true say('provider ' .. name, ...) end
    return f and f(...)
  end)
end
api.nvim_set_decoration_provider(ns, {
  on_start = provider('start'), on_buf = provider('buf'), on_win = provider('win'), on_line = provider('line'),
  on_range = provider('range', function() return 1, 0 end), on_end = provider('end'),
})
vim.cmd 'redraw!'
api.nvim_set_decoration_provider(ns, { on_win = provider('win2', function()
  api.nvim_set_decoration_provider(ns, {})
  collect()
  say('provider runs on')
  return false
end) })
vim.cmd 'redraw!'
collect()
for name, f in pairs { range = function() return 'x', {} end } do
  api.nvim_set_decoration_provider(ns, { ['on_' .. name] = f })
  vim.cmd 'redraw!'
end
api.nvim_set_decoration_provider(ns, { on_win = function() error('from provider') end })
for _ = 1, 5 do vim.cmd 'redraw!' end
say('messages', messages())
api.nvim_set_decoration_provider(ns, {})

-- listeners of the UI
vim.ui_attach(ns, { ext_messages = true }, tracked('ui', function(mark, event)
  if event == 'msg_show' then
    vim.ui_detach(ns)
    collect()
    say('ui runs on', mark ~= nil, event)
  end
end))
vim.cmd 'echo "text"'
vim.cmd 'redraw'
collect()
vim.ui_attach(ns, { ext_messages = true }, tracked('old ui', function() end))
vim.ui_attach(ns, { ext_messages = true }, function() end)
collect()
vim.ui_detach(ns)
try('ui_attach without widget', vim.ui_attach, ns, {}, function() end)
try('ui_attach with a wrong key', vim.ui_attach, ns, { a = true }, function() end)

-- options and expressions with a Lua function
_G.expression = function(a) return { a, { b = a } } end
say('luaeval', vim.fn.luaeval('expression(_A)', { 1, vim.empty_dict() }))
say('v:lua', vim.fn.eval('v:lua.expression("x")'))
try('luaeval raises', vim.fn.luaeval, 'error("from luaeval")')
try('call a function value', vim.fn.call, function(...) return { ... } end, { 1, 'a', vim.NIL })

-- what nvim_buf_call and nvim_win_call return
say('buf_call', api.nvim_buf_call(buf, function() return print end) == print, api.nvim_buf_call(buf, function() end))
say('win_call', api.nvim_win_call(0, function() return { 1, 2 }, 3 end))
try('buf_call raises', api.nvim_buf_call, buf, function() error('from buf_call') end)
try('win_call raises a table', api.nvim_win_call, 0, function() error({ 1 }) end)

-- Lua values as API values
local function through(value) return api.nvim_exec_lua('return ...', { value }) end
local deep = {}
for _ = 1, 40 do deep = { deep, { k = deep[1] and 1 or {} } } end
for name, value in vim.spairs {
  a_list = { 1, 2.5, 'x', true, vim.NIL }, b_dict = { a = { b = { c = {} } }, d = vim.empty_dict() }, c_empty = {},
  d_text = '', e_nul = 'a\0b', f_deep = deep, g_mixed = { 1, a = 2 }, h_holes = { 1, nil, 3 }, i_float_key = { [1.5] = 1 },
  j_function = { print }, k_function_in_dict = { a = { b = print } }, l_bool_key = { [true] = 1 }, m_big = 2 ^ 60, n_inf = -math.huge,
  o_type = { [vim.type_idx] = vim.types.float, [vim.val_idx] = 3 }, p_array = { [vim.type_idx] = vim.types.array },
  q_dict = { [vim.type_idx] = vim.types.dictionary, a = 1 }, r_zero = { [0] = 1 }, s_negative = { [-1] = 1 }, t_userdata = newproxy(),
} do
  try('set_var ' .. name, api.nvim_set_var, 'x', value)
  try('get_var ' .. name, api.nvim_get_var, 'x')
  try('exec_lua ' .. name, through, value)
  try('cmd ' .. name, api.nvim_exec_autocmds, 'User', { pattern = 'none', data = value })
  try('eval ' .. name, vim.fn.json_encode, value)
end
local endless = {}
endless.a = { endless }
try('endless', api.nvim_set_var, 'x', endless)
try('endless list', api.nvim_call_function, 'len', { endless })
try('list wanted', api.nvim_call_function, 'len', { a = 1 })
try('list wanted, got text', api.nvim_call_function, 'len', 'x')
try('dict wanted', api.nvim_open_win, 0, false, { 1, 2 })
try('wrong key', api.nvim_open_win, 0, false, { [''] = 1 })
try('wrong key 2', api.nvim_buf_attach, 0, false, { on_x = 1 })
try('wrong key with NUL', api.nvim_buf_attach, 0, false, { ['a\0b'] = 1 })
try('chunk does not compile', api.nvim_exec_lua, 'return (', {})
try('chunk raises', api.nvim_exec_lua, 'error("from chunk")', {})
try('chunk raises nil', api.nvim_exec_lua, 'error()', {})
try('chunk raises NUL', api.nvim_exec_lua, 'error("a\\0b", 0)', {})
try('chunk returns', api.nvim_exec_lua, 'return nil, 1', {})
try('paste', api.nvim_paste, 'p\nq', true, -1)
say('lines', api.nvim_buf_get_lines(buf, 0, -1, true))
try('proc info', function() return api.nvim_get_proc(vim.uv.os_getpid()).pid == vim.uv.os_getpid() end)
api.nvim_create_autocmd('VimLeave', { callback = tracked('last', function() say('leaves') end) })
say('last line')
vim.cmd 'qall!'
"""


def run(binary: Path, tag: str) -> list[str]:
    with tempfile.TemporaryDirectory(prefix="parity-") as tmp:
        work = Path(tmp)
        probe, out = work / "probe.lua", work / "out"
        probe.write_text(SCRIPT, encoding="utf-8")
        end = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "probe.lua"],
            cwd=work, env=editor_env(binary, work, PARITY_OUT=str(out)), stdin=subprocess.DEVNULL,
            capture_output=True, timeout=120, check=False,
        )
        lines = out.read_text(encoding="utf-8", errors="replace").splitlines()
    assert "last line" in lines, f"{tag} ended early ({end.returncode}): {lines[-3:]} {end.stderr[-1500:]!r}"
    lines += [f"exit {end.returncode}", *end.stderr.decode(errors="replace").splitlines()]
    return [re.sub(r"[^\s']*probe\.lua", "probe.lua", re.sub(r"0x[0-9a-f]+", "0x", line)) for line in lines]


def main() -> None:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    want, have = run(pinned_nvim(), "nvim"), run(binary, "rvim")
    wrong = [f"nvim: {w}\n  rvim: {h}" for w, h in zip(want, have) if w != h]
    assert not wrong, f"{len(wrong)} lines differ:\n" + "\n".join(wrong[:20])
    assert len(want) == len(have), f"{len(want)} lines in nvim, {len(have)} in rvim"
    print(f"lua_reference_lifecycle_parity: {len(want)} lines are equal")


if __name__ == "__main__":
    main()
