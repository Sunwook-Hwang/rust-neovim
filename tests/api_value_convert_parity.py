#!/usr/bin/env python3
"""API values and Vimscript values convert into each other like in nvim 0.12.6.

Each case evaluates a Vimscript expression through the API (Vimscript -> API value), stores the
result as a variable (API value -> Vimscript) and reads it back both ways: nesting beyond the
converter's inline depth, empty containers, blobs, NUL bytes, special keys, function references
and self-referencing containers.
"""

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
local function show(v)
  return (vim.inspect(v):gsub('<function %d+>', '<function>'):gsub('0x%x+', '0x'))
end
local function case(name, f, ...)
  local r = { pcall(f, ...) }
  out[#out + 1] = name .. ' => ' .. show(r)
end
local function nested(open, close, depth, core)
  return open:rep(depth) .. core .. close:rep(depth)
end
vim.cmd([=[
function! Script(x) dict abort
  return [a:x, self]
endfunction
let g:cycle_list = [1]
call add(g:cycle_list, g:cycle_list)
let g:cycle_dict = {'a': 1}
let g:cycle_dict.me = g:cycle_dict
let g:shared = [[1, 2]]
let g:shared = [g:shared[0], g:shared[0], {'s': g:shared[0]}]
]=])
local exprs = {
  '1', '-7', '1.5', '0.0/0.0', 'v:true', 'v:false', 'v:null', "'text'", "''", '"a\\nb"', '"\\xff"',
  '[]', '{}', '[[]]', '[{}]', "{'a': []}", "{'': 1}", "{'k': {'': [v:null, 1.5, 'x']}}",
  '0z', '0z00ff10', '[0z, 0z01]', 'v:_null_list', 'v:_null_dict', 'v:_null_string', 'v:_null_blob',
  '[v:_null_list, v:_null_dict, v:_null_string, v:_null_blob]',
  "function('Script')", "function('Script', [1])", "[function('len')]", "{'f': function('len')}",
  '{x -> x + 1}', 'g:cycle_list', 'g:cycle_dict', 'g:shared', 'range(40)',
  "{'_TYPE': v:msgpack_types.map, '_VAL': [['a', 1], ['b', [2]]]}",
  "{'_TYPE': v:msgpack_types.map, '_VAL': [[1, 2]]}",
  "{'_TYPE': v:msgpack_types.string, '_VAL': [\"a\\nb\", 'c']}",
  "{'_TYPE': v:msgpack_types.integer, '_VAL': [1, 0, 0, 5]}",
  nested('[', ']', 15, '1'), nested('[', ']', 16, '1'), nested('[', ']', 17, '1'),
  nested("{'k': ", '}', 40, '[1, 2]'), nested("[0, {'k': ", ', }, 9]', 12, "'x'"),
  'nosuch', '[1, nosuch]', "[1, 2", "{'a': 1",
}
for _, e in ipairs(exprs) do
  case('eval ' .. e, vim.api.nvim_eval, e)
  local ok, v = pcall(vim.api.nvim_eval, e)
  if ok then
    case('set ' .. e, vim.api.nvim_set_var, 'x', v)
    case('string ' .. e, vim.api.nvim_eval, 'string(g:x)')
    case('get ' .. e, vim.api.nvim_get_var, 'x')
    case('call ' .. e, vim.api.nvim_call_function, 'type', { v })
    case('echo ' .. e, vim.api.nvim_call_function, 'string', { { v, { k = v } } })
  end
end
-- Values that only the API side can hold.
for i, v in ipairs({
  { ['a\0b'] = 1 }, 'a\0b', { 'a\0b', '\0' }, vim.empty_dict(), { 1, vim.NIL, 'x' },
  { a = { b = { 1, { c = vim.NIL } } } }, function(x) return { x, x } end,
  { f = function() return 'called' end }, { 1, function() return 'in list' end },
}) do
  case('api set ' .. i, vim.api.nvim_set_var, 'y', v)
  case('api type ' .. i, vim.api.nvim_eval, 'type(g:y)')
  case('api string ' .. i, vim.api.nvim_eval, "substitute(string(g:y), '<lambda>\\d\\+', 'L', 'g')")
  case('api get ' .. i, vim.api.nvim_get_var, 'y')
end
case('lua funcref', vim.api.nvim_eval, 'g:y[1]()')
vim.api.nvim_set_var('f', function(x) return { x, { x } } end)
case('call funcref', vim.api.nvim_eval, "g:f({'a': 1})")
case('copy', vim.api.nvim_eval, '[g:f(1), g:f([])]')
case('dict function', vim.api.nvim_call_dict_function, { n = 4, f = 'Script' }, 'Script', { 3 })
case('dict by name', vim.api.nvim_call_dict_function, 'g:cycle_dict', 'nosuch', {})
case('released', function()
  -- Containers and functions built by the API must be collectable.
  for _ = 1, 50 do
    vim.api.nvim_set_var('z', { a = { { b = {} } }, f = function() end })
    vim.api.nvim_call_function('garbagecollect', { true })
  end
  vim.api.nvim_del_var('z')
  return vim.api.nvim_eval('string(g:shared)')
end)
io.stdout:write(table.concat(out, '\n') .. '\n')
"""


def run(binary: Path, base: Path, runtime: Path | None) -> list[str]:
    script = base / "probe.lua"
    script.write_text(PROBE)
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
    with tempfile.TemporaryDirectory(prefix="rvi-api-convert-") as tmp:
        base = Path(tmp).resolve()
        got = run(binary, base, merged_runtime(base))
        want = run(ORACLE, base, None)
    differ = [(g, w) for g, w in zip(got, want) if g != w]
    for g, w in differ[:10]:
        print(f"  rvi:  {g[:300]}\n  nvim: {w[:300]}")
    assert not differ and len(got) == len(want), f"{len(differ)} lines differ"
    assert sum(" => " in line for line in want) > 200, "the probe did not run to its end"
    print(f"api_value_convert_parity: ok ({len(want)} lines match nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
