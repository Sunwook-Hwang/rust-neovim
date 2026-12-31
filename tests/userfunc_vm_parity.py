#!/usr/bin/env python3
"""Parity and benchmark for RS-044 (pre-compiled Vimscript userfunc bytecode VM)."""

from __future__ import annotations

# mode: bare --clean (Lua defaults)

import json
import os
import subprocess
import sys
import tempfile
from _editor_env import editor_env, oracle_path


LUA_PROBE = r"""
local out_path = vim.env.PROBE_OUT
local res = {}

vim.cmd([[
  function! Rs044Branch(n)
    " comment line
    let acc = 0
    if a:n < 0
      return -1
    elseif a:n == 0
      let acc = 10
    elseif a:n == 1
      let acc = 20
    else
      let acc = a:n * 3
    endif
    return acc + 1
  endfunction

  function! Rs044Loop(n)
    let i = 0
    let sum = 0
    while i < a:n
      let i += 1
      if i == 3
        continue
      endif
      if i > 7
        break
      endif
      let sum += i
    endwhile
    return sum
  endfunction

  function! Rs044Fib(n)
    if a:n <= 1
      return a:n
    endif
    return Rs044Fib(a:n - 1) + Rs044Fib(a:n - 2)
  endfunction

  function! Rs044Redef()
    return 'v1'
  endfunction

  function! Rs044Try(x)
    let out = ''
    try
      let out .= a:x
    finally
      let out .= ':done'
    endtry
    return out
  endfunction
]])

res.branch = {
  vim.fn.Rs044Branch(-5),
  vim.fn.Rs044Branch(0),
  vim.fn.Rs044Branch(1),
  vim.fn.Rs044Branch(4),
}
res.loop = vim.fn.Rs044Loop(20)
res.fib = vim.fn.Rs044Fib(12)
res.redef_v1 = vim.fn.Rs044Redef()
vim.cmd([[
  function! Rs044Redef()
    return 'v2'
  endfunction
]])
res.redef_v2 = vim.fn.Rs044Redef()
res.try_fallback = vim.fn.Rs044Try('ok')

-- Benchmark 1: 3,000 calls to Rs044Branch + 1,000 calls to Rs044Loop
local t0 = vim.uv.hrtime()
local total = 0
for i = 1, 3000 do
  total = total + vim.fn.Rs044Branch(i % 5)
end
for _ = 1, 1000 do
  total = total + vim.fn.Rs044Loop(10)
end
local t1 = vim.uv.hrtime()
res.bench_total = total
res.bench_ms = (t1 - t0) / 1e6

-- Benchmark 2: runtime indent/lua.vim GetLuaIndent() parity + timing
vim.cmd('enew!')
vim.cmd('runtime indent/lua.vim')
local lua_lines = {}
for i = 1, 200 do
  table.insert(lua_lines, 'local function f' .. i .. '(x)')
  table.insert(lua_lines, 'if x > 0 then')
  table.insert(lua_lines, 'return x + 1')
  table.insert(lua_lines, 'end')
  table.insert(lua_lines, 'end')
end
vim.api.nvim_buf_set_lines(0, 0, -1, false, lua_lines)
local t2 = vim.uv.hrtime()
vim.cmd('silent normal! gg=G')
local t3 = vim.uv.hrtime()
res.lua_indent_sample = vim.api.nvim_buf_get_lines(0, 0, 10, false)
res.lua_indent_ms = (t3 - t2) / 1e6

local f = assert(io.open(out_path, 'w'))
f:write(vim.json.encode(res))
f:close()
vim.cmd('qa!')
"""


def run_probe(binary: str, tmpdir: str, label: str, vimruntime: str | None = None) -> dict:
    lua_path = os.path.join(tmpdir, f"probe_{label}.lua")
    out_path = os.path.join(tmpdir, f"out_{label}.json")
    with open(lua_path, "w", encoding="utf-8") as f:
        f.write(LUA_PROBE)
    env = editor_env(binary)
    if vimruntime:
        env["VIMRUNTIME"] = vimruntime
    env["PROBE_OUT"] = out_path
    proc = subprocess.run(
        [binary, "--clean", "--headless", "-u", "NONE", "-S", lua_path],
        env=env,
        capture_output=True,
        text=True,
        timeout=30,
    )
    if proc.returncode != 0:
        raise AssertionError(
            f"{label} ({binary}) exited {proc.returncode}\n"
            f"stdout: {proc.stdout}\nstderr: {proc.stderr}"
        )
    with open(out_path, encoding="utf-8") as f:
        return json.load(f)


def main() -> int:
    rvi_bin = sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim"
    ref_bin = oracle_path()
    if not ref_bin:
        print("FAIL: official nvim not found in PATH", file=sys.stderr)
        return 1

    repo_root = os.path.dirname(os.path.abspath(__file__))
    while not os.path.isfile(os.path.join(repo_root, 'Cargo.toml')) or not os.path.isdir(os.path.join(repo_root, 'runtime')):
        repo_root = os.path.dirname(repo_root)
    rvi_rt = os.path.join(repo_root, "runtime")

    with tempfile.TemporaryDirectory(prefix="userfunc-vm-parity-") as tmpdir:
        rvi = run_probe(rvi_bin, tmpdir, "rvi", vimruntime=rvi_rt)
        ref = run_probe(ref_bin, tmpdir, "nvim")

    for key in (
        "branch",
        "loop",
        "fib",
        "redef_v1",
        "redef_v2",
        "try_fallback",
        "bench_total",
        "lua_indent_sample",
    ):
        if rvi[key] != ref[key]:
            print(f"FAIL: mismatch on {key}", file=sys.stderr)
            print("  rvi:", json.dumps(rvi[key]), file=sys.stderr)
            print("  ref:", json.dumps(ref[key]), file=sys.stderr)
            return 1

    print(
        f"PASS userfunc_vm_parity: "
        f"4k_calls rvi={rvi['bench_ms']:.2f}ms vs nvim={ref['bench_ms']:.2f}ms; "
        f"lua_indent_1k rvi={rvi['lua_indent_ms']:.2f}ms vs nvim={ref['lua_indent_ms']:.2f}ms"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
