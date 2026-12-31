#!/usr/bin/env python3
"""The API functions that read, set and delete g:, v:, b:, w: and t: variables answer like nvim
0.12.6: results, error texts, locked, fixed and read-only entries, watchers (also
one that deletes the variable while the API deletes it) and odd keys.
"""

from __future__ import annotations

import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from _editor_env import editor_env, oracle_path  # noqa: E402
from defaults_harness import resolve_binary  # noqa: E402
import subprocess  # noqa: E402

PROBE = r"""
local api, out = vim.api, {}
local function add(s) out[#out + 1] = (s:gsub('\n', '\\n'):gsub('%z', '\\0')) end
local function shown(v)
  return vim.inspect(v, { newline = ' ', indent = '', process = function(x) return type(x) == 'function' and '<func>' or x end })
end
local function run(name, ...)
  add(('%s%s => %s'):format(name, shown({ ... }), shown({ pcall(api[name], ...) })))
end
local log = {}
_G.watched = function(d, k, v) log[#log + 1] = k .. ' ' .. vim.fn.string(v) end
vim.cmd([=[
let g:plain = 5 | let g:text = "a\nb" | let g:list = [1, [2, {'x': v:null}], {}] | let g:dict = {'n': {'m': [v:true, 1.5]}, 'e': {}}
let g:locked = 1 | lockvar g:locked
const g:const = [1, 2]
let g:blob = 0z0102 | let g:null_list = v:_null_list | let g:null_dict = v:_null_dict | let g:null_string = v:_null_string
let g:Func = function('len') | let g:Part = function('len', ['abc']) | let g:Lam = {-> 1}
let g:self = {} | let g:self.me = g:self
let b:x = 'buf' | let w:x = 'win' | let t:x = 'tab'
]=])
vim.fn.mkdir('rtp/autoload/pack', 'p')
vim.fn.writefile({ 'let g:auto#var = [1, 2]', 'let g:count = get(g:, "count", 0) + 1' }, 'rtp/autoload/auto.vim')
vim.fn.writefile({ 'let g:pack#inner#var = "deep"' }, 'rtp/autoload/pack/inner.vim')
vim.fn.writefile({ 'throw "in autoload"' }, 'rtp/autoload/bad.vim')
vim.opt.rtp:prepend(vim.fn.getcwd() .. '/rtp')

local keys = { 'plain', 'text', 'list', 'dict', 'locked', 'const', 'blob', 'null_list', 'null_dict', 'null_string', 'Func', 'Part', 'Lam', 'self', 'x', 'nope', '', 'a\0b', 'plain\0b', 'new key', 'é', 'changedtick',
  'auto#var', 'auto#none', 'pack#inner#var', 'bad#var', '#', '#x', 'x#', 'missing#file' }
for _, k in ipairs(keys) do run('nvim_get_var', k) run('nvim_buf_get_var', 0, k) run('nvim_win_get_var', 0, k) run('nvim_tabpage_get_var', 0, k) run('nvim_get_vvar', k) end
run('nvim_get_var', 'count')
local values = { 1, 2.5, 'text', 'nul\0byte', true, vim.NIL, {}, vim.empty_dict(), { 1, { 2, { a = { b = 3 } } } }, { k = { 1, 2 }, [''] = 'empty' }, function() end }
local names = { 'plain', 'list', 'locked', 'const', 'Func', 'new', 'new', '', 'n\0x', 'n\0y', 'n', 'lower', 'sp ace' }
for _, v in pairs(values) do
  for _, k in ipairs(names) do
    run('nvim_set_var', k, v) run('nvim_get_var', k) run('nvim_buf_set_var', 0, k, v) run('nvim_buf_get_var', 0, k)
    run('nvim_win_set_var', 0, k, v) run('nvim_tabpage_set_var', 0, k, v)
  end
  add(shown(vim.fn.sort(vim.fn.keys(vim.fn.eval('b:')))))
  for _, k in ipairs({ 'n', 'n\0x', 'lower', 'locked' }) do run('nvim_del_var', k) run('nvim_buf_del_var', 0, k) run('nvim_win_del_var', 0, k) run('nvim_tabpage_del_var', 0, k) run('nvim_del_var', k) end
end
for _, k in ipairs({ 'errmsg', 'count', 'hlsearch', 'searchforward', 'oldfiles', 'version', 'this_session', 'register', 'char', 'nope', '', 'true', 'completed_item', 'event', 'statusmsg', 'shell_error', 'lnum', 'errors', 'swapchoice' }) do
  run('nvim_get_vvar', k)
  for _, v in ipairs({ 0, 1, 'str', { 1 }, { a = 1 }, true, 1.5 }) do if k ~= 'version' or v == 1 then run('nvim_set_vvar', k, v) end end
  if k ~= 'version' then run('nvim_get_vvar', k) end
end
run('nvim_buf_del_var', 0, 'changedtick') run('nvim_buf_set_var', 0, 'changedtick', 1)
for _, bad in ipairs({ -1, 999, 'x', 1.5 }) do
  for _, s in ipairs({ 'buf', 'win', 'tabpage' }) do run('nvim_' .. s .. '_get_var', bad, 'x') run('nvim_' .. s .. '_set_var', bad, 'x', 1) run('nvim_' .. s .. '_del_var', bad, 'x') end
end
for _, bad in ipairs({ 5, true, {} }) do run('nvim_get_var', bad) run('nvim_set_var', bad, 1) run('nvim_del_var', bad) end
run('nvim_get_var') run('nvim_set_var', 'x') run('nvim_set_var', 'x', 1, 2)
for _, f in ipairs({ { 'vim_set_var', 'old', 1 }, { 'vim_set_var', 'old', { 2 } }, { 'vim_del_var', 'old' }, { 'vim_del_var', 'old' }, { 'buffer_set_var', 0, 'old', 'v' }, { 'buffer_set_var', 0, 'old', 'w' }, { 'buffer_del_var', 0, 'old' }, { 'window_set_var', 0, 'old', 1 },
  { 'window_del_var', 0, 'old' }, { 'tabpage_set_var', 0, 'old', 1 }, { 'tabpage_del_var', 0, 'old' }, { 'buffer_set_var', 99, 'old', 1 }, { 'vim_set_var', 'locked', 1 } }) do if api[f[1]] then run(unpack(f)) end end

vim.cmd([[
func! Watch(d, k, v)
  call v:lua.watched(a:d, a:k, a:v)
endfunc
func! Drop(d, k, v)
  call v:lua.watched(a:d, a:k, a:v)
  silent! unlet g:drop
endfunc
call dictwatcheradd(g:, 'w*', 'Watch') | call dictwatcheradd(b:, 'w*', 'Watch') | call dictwatcheradd(v:, 'errmsg', 'Watch') | call dictwatcheradd(v:, 'hlsearch', 'Watch')
]])
for _, v in pairs(values) do if type(v) ~= 'function' then run('nvim_set_var', 'watch', v) run('nvim_buf_set_var', 0, 'watch', v) end end
run('nvim_set_var', 'w\0z', 3) run('nvim_set_var', 'w\0z', 4) run('nvim_get_var', 'w') run('nvim_del_var', 'watch') run('nvim_buf_del_var', 0, 'watch') run('nvim_del_var', 'watch')
run('nvim_set_vvar', 'errmsg', 'seen') run('nvim_set_vvar', 'errmsg', 5) run('nvim_set_vvar', 'hlsearch', 0) run('nvim_set_vvar', 'hlsearch', 'x')
vim.cmd([[call dictwatcheradd(g:, 'drop', 'Drop')]])
run('nvim_set_var', 'drop', { 1 }) run('nvim_get_var', 'drop')
vim.cmd([[
func! Gone(d, k, v)
  if !has_key(a:v, 'new') | call remove(a:d, a:k) | endif
endfunc
call dictwatcheradd(g:, 'gone', 'Gone') | call dictwatcheradd(b:, 'gone', 'Gone')
]])
-- It frees it twice, which ends nvim with glibc: there only rvim runs this.
for i = 1, vim.env.WITHOUT_GONE and 0 or 300 do
  api.nvim_set_var('gone', { i }) api.nvim_buf_set_var(0, 'gone', { a = i }) api.nvim_del_var('gone') api.nvim_buf_del_var(0, 'gone')
end
-- nvim reads the freed entry here and sets v:errmsg to an internal error (E685): not compared.
vim.v.errmsg = '' log[#log] = nil
run('nvim_get_var', 'gone') run('nvim_buf_get_var', 0, 'gone') run('nvim_del_var', 'gone')
vim.g.watch_g = { 1, 2 } vim.g.watch_g = nil vim.b.watch_b = 'b' vim.b.watch_b = nil vim.w.y = 1 vim.t.y = { z = 1 } add(shown({ vim.w.y, vim.t.y, vim.g.nope, vim.v.errmsg }))
add(shown({ pcall(function() vim.g.locked = 2 end) })) add(shown({ pcall(function() vim.g.locked = nil end) })) add(shown({ pcall(function() vim.b.changedtick = nil end) })) add(shown({ pcall(function() vim.v.count = 3 end) }))
for _, l in ipairs(log) do add('watch: ' .. l) end
-- A name with a NUL becomes the part before it, which can be taken (#707).
for _, scope in ipairs({ 'g', 'b', 'w', 't' }) do
  local vars = vim[scope]
  for _, taken in ipairs({ false, true }) do
    vars.nul = taken and 1 or nil
    for _, value in ipairs({ 2, 3, { a = 1 } }) do
      vim.v.errmsg = ''
      local done = pcall(function() vars['nul\0c'] = value end)
      add(('%s %s %s %s'):format(scope, shown({ done, taken, value }), shown({ vars.nul, vars['nul\0c'] }), vim.v.errmsg))
    end
    pcall(function() vars['nul\0c'] = nil end)
    add(scope .. ' ' .. shown({ vars.nul }))
  end
end
vim.fn.writefile(out, 'out.txt')
"""


def run(binary: str | Path, base: Path, **extra: str) -> list[str]:
    base.mkdir()
    (base / "probe.lua").write_text(PROBE, encoding="utf-8")
    r = subprocess.run(
        [str(binary), "--clean", "-n", "-i", "NONE", "--headless", "-l", "probe.lua"],
        env=editor_env(binary, base, **extra), cwd=base, capture_output=True, timeout=120,
        stdin=subprocess.DEVNULL, text=True, errors="replace",
    )
    assert r.returncode == 0, f"{binary}: rc={r.returncode}\n{r.stderr[-1500:]}"
    text = (base / "out.txt").read_text(encoding="utf-8", errors="surrogateescape")
    return text.replace(str(base), "BASE").splitlines()


def main() -> int:
    binary = resolve_binary(sys.argv)
    with tempfile.TemporaryDirectory(prefix="rvi-api-variables-") as tmp:
        base = Path(tmp).resolve()
        extra = {} if sys.platform == "darwin" else {"WITHOUT_GONE": "1"}
        got, want = run(binary, base / "rvi"), run(oracle_path(), base / "nvim", **extra)
    differ = [(g, w) for g, w in zip(got, want) if g != w]
    for g, w in differ[:12]:
        print(f"  rvi:  {ascii(g[:220])}\n  nvim: {ascii(w[:220])}")
    assert not differ and len(got) == len(want), f"{len(differ)} lines differ"
    assert len(want) > 1300, f"the probe did not run to its end: {len(want)}"
    if sys.platform == "linux":
        print("api_variables_parity: only rvim runs the watcher that deletes its variable: nvim frees it twice, and glibc ends it")
    print(f"api_variables_parity: ok ({len(want)} lines match nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
