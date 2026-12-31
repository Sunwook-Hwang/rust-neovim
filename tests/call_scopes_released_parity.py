#!/usr/bin/env python3
"""The scopes of a call as in nvim 0.12.6: `a:000` with 21 arguments, and when a call that is over lets its values go.

A method or a partial can give a function 21 arguments: `a:0` counts them, `a:000` has the first 20. A closure keeps the
call in which it was made; when that was a lambda without `a:`, the closure is gone and nobody else has its `l:`, the values
go at once, not at the next garbage collection. A Lua function among them shows it: `nvim__stats()` counts its references.

Not here: `func! Inner() closure` again and again, where nvim forgets the reference of the function it replaces.

usage: call_scopes_released_parity.py <binary>
"""

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

SCRIPT = r"""
local f = io.open(vim.env.OUT,'w')
local function P(n, ...) f:write(n, ' ', (vim.inspect({...}, {newline=' ', indent=''}):gsub('0x%x+','PTR')), '\n') f:flush() end
vim.cmd [[
func V(...) dict
  return [a:0, len(a:000), a:0 ? a:000[-1] : '', get(a:, a:0, 'none'), len(keys(a:))]
endfunc
func W(first, ...)
  return [a:0, len(a:000), a:0 ? a:000[-1] : '', get(a:, a:0, 'none')]
endfunc
func Keep(...)
  let g:kept = a:000
  return a:
endfunc
func Named(l)
  func! Inner(k) closure
    return [a:l, a:k]
  endfunc
  return funcref('Inner')
endfunc
func Two(v)
  let l:x = a:v
  let one = {-> l:x}
  let two = {-> a:v}
  return [one, two]
endfunc
func KeepScope(v)
  let g:scope = l:
  let g:args = a:
  return {-> a:v}
endfunc
]]
for _, n in ipairs{0,1,18,19,20} do
  local args = table.concat(vim.fn.range(1, n), ',')
  local more = args == '' and '' or ',' .. args
  for _, call in ipairs{ '"r"->Keep('..args..')', '"r"->W('..args..')', 'function("W",["p"])('..args..')', '"r"->function("W",["p"])('..args..')', '{... -> [a:0, a:000]}('..args..')', '"r"->{... -> [a:0, a:000]}('..args..')',
    '"r"->call([' .. args .. '])', 'call("W",range('..n..'))', 'call(function("V",["p"],{"d":1}),range('..n..'))', 'function("V",range('..n..'),{})(1)', 'function("V",range('..n..'),{})()' } do
    vim.v.errmsg = '' P(n .. call:gsub('%d+','n'):sub(1,30), pcall(vim.api.nvim_eval, call)) P('kept', vim.fn.eval('get(g:,"kept",[])->len()'))
  end
end
-- what is held by a call that is over: a Lua function counts its references
local function count() return vim.api.nvim__stats().lua_refcount end
local function held(name, expr)
  collectgarbage() collectgarbage() local before = count()
  for _ = 1, 5 do vim.g.expr = expr; vim.fn.LuaTry(function() return 1 end) end
  collectgarbage() collectgarbage() local after = count()
  vim.cmd 'call test_garbagecollect_now()' P(name, after - before, count() - before)
end
vim.cmd [[
func LuaTry(fn)
  let L = a:fn
  silent! execute g:expr
endfunc
]]
vim.v.testing = 1
for i, e in ipairs{ 'call map([L], {i, v -> {-> v}})[0]()', 'call map([L], {i, v -> {-> 1}})', 'let g:k = map([L], {i, v -> {-> v}}) | unlet g:k', 'let g:k = map([L], {i, v -> {-> {-> v}}}) | let g:m = g:k[0]() | unlet g:k g:m',
  'let t = Two(L) | unlet t[0] | unlet t', 'call KeepScope(L)', 'let t = KeepScope(L) | unlet t | unlet g:scope g:args', 'let t = KeepScope(L) | unlet g:scope | unlet g:args | unlet t', 'call Keep(L)', 'let t = {x -> {-> x}}(L) | call t() | unlet t',
  'let d = {"a": L} | let d.f = {-> d} | unlet d', 'call timer_start(0, {x -> {-> L}})', 'call sort([L, L], {a, b -> [{-> a}, 0][1]})', 'call filter([L], {i, v -> [{-> v}, 0][1]})', 'let x = reduce([1,2], {a, v -> [{-> a}, L]}, L) | unlet x' } do held('held ' .. i, e) end
f:write('done\n') f:close() vim.cmd'qa!'
"""


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as directory:
        script, out = Path(directory, "t.lua"), Path(directory, "out")
        script.write_text(SCRIPT)
        subprocess.run(
            [binary, "--headless", "-n", "-i", "NONE", "--clean", "-S", str(script)],
            env=editor_env(binary, directory, OUT=str(out)), cwd=directory, stdin=subprocess.DEVNULL, capture_output=True, timeout=60,
        )
        return out.read_text(errors="replace").splitlines() if out.exists() else []


def main() -> int:
    ours, nvim = run(Path(sys.argv[1]).resolve()), run(Path(pinned_nvim()))
    if nvim[-1:] != ["done"]:
        sys.exit("FAIL: no answer of nvim")
    different = [(a, b) for a, b in zip(ours, nvim) if a != b]
    for a, b in different[:12]:
        print(f"rvim: {a[:300]}\nnvim: {b[:300]}")
    failed = bool(different) or len(ours) != len(nvim)
    print(f"FAIL: {len(different)} lines differ" if failed else f"PASS: {len(ours)} lines")
    return failed


if __name__ == "__main__":
    sys.exit(main())
