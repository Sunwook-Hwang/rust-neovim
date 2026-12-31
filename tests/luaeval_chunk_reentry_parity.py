#!/usr/bin/env python3
"""#112: reentrant luaeval()/v:lua of the same text never re-binds a running chunk's environment.

nvim 0.12.6 compiles every luaeval() chunk fresh; rvim's compiled-chunk cache must behave the same:
a running chunk is checked out of the cache, so a reentrant call of the same text gets its own
function, and setfenv() inside one call never leaks into the next. Covers depth 1 and 3 reentry,
an error raised inside the reentrant call (E5108 path), repeated calls after reentry, and v:lua.
Usage: luaeval_chunk_reentry_parity.py RVIM [NVIM_ORACLE]
"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

CASE = r"""
local out = {}
local expr = 'Bridge(_A) .. Marker'
_G.Marker = 'global'
_G.Bridge = function(depth)
  if depth == 0 then return 'inner=' end
  local caller = debug.getinfo(2, 'f').func
  setfenv(caller, setmetatable({ Marker = 'outer' .. depth }, { __index = _G }))
  return vim.fn.luaeval(expr, depth - 1) .. ';outer' .. depth .. '='
end
out[#out + 1] = vim.fn.luaeval(expr, 1)
out[#out + 1] = vim.fn.luaeval(expr, 3)
out[#out + 1] = vim.fn.luaeval(expr, 0)
out[#out + 1] = vim.fn.luaeval(expr, 1)
-- an error inside the reentrant call
_G.Boom = function(d)
  local caller = debug.getinfo(2, 'f').func
  setfenv(caller, setmetatable({ Marker = 'boom-outer' }, { __index = _G }))
  if d > 0 then
    local ok, e = pcall(vim.fn.luaeval, 'Boom(_A) .. Marker', d - 1)
    return (ok and 'ok' or tostring(e):match('E%d+')) .. '|'
  end
  error('x')
end
out[#out + 1] = select(2, pcall(vim.fn.luaeval, 'Boom(_A) .. Marker', 1))
out[#out + 1] = vim.fn.luaeval('Marker')
-- setfenv(1) inside a chunk does not leak into the next call of the same text
out[#out + 1] = vim.fn.luaeval('(function() local m = Marker; setfenv(2, {Marker = "x"}) return m end)() .. Marker')
out[#out + 1] = vim.fn.luaeval('(function() local m = Marker; setfenv(2, {Marker = "x"}) return m end)() .. Marker')
-- v:lua path
_G.VBridge = function(d)
  if d == 0 then return 'v0' end
  return vim.fn.eval('v:lua.VBridge(' .. (d - 1) .. ')') .. '<' .. d
end
out[#out + 1] = vim.fn.eval('v:lua.VBridge(2)')
io.stdout:write(vim.json.encode(out))
"""

EXPECTED = json.loads(r"""["inner=global;outer1=outer1", "inner=global;outer1=outer1;outer2=outer2;outer3=outer3", "inner=global", "inner=global;outer1=outer1", "E5108|boom-outer", "global", "globalx", "globalx", "v0<1<2"]""")


def run(binary: str):
    with tempfile.TemporaryDirectory(prefix="luaeval-reentry-") as tmp:
        Path(tmp, "case.lua").write_text(CASE)
        r = subprocess.run([binary, "--clean", "--headless", "-i", "NONE", "-n", "-l", "case.lua"], env=editor_env(binary), cwd=tmp,
                           capture_output=True, text=True, timeout=30, stdin=subprocess.DEVNULL)
        try:
            return json.loads(r.stdout)
        except ValueError:
            return f"<no json rc={r.returncode} out={r.stdout[:300]!r} err={r.stderr[:300]!r}>"


def main() -> int:
    rvim = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim")
    got = run(rvim)
    ok = got == EXPECTED
    print(f"[{'OK' if ok else 'FAIL'}] rvim luaeval reentry: {got}")
    if len(sys.argv) > 2 and Path(sys.argv[2]).exists():
        want = run(sys.argv[2])
        same = want == EXPECTED
        print(f"[{'OK' if same else 'FAIL'}] nvim oracle matches the expectation" + ("" if same else f": {want}"))
        ok = ok and same
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
