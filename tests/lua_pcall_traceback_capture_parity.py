#!/usr/bin/env python3
"""#114: luaeval()/:lua use the `debug.traceback` captured at pcall entry, like nvim 0.12.6.

nvim's `nlua_pcall` reads `debug.traceback` before calling the chunk, so a replacement installed
while the chunk runs does not handle that chunk's error, and a non-function value at entry gives
"error in error handling". Only the first line of each message is compared (tracebacks hold
addresses). Usage: lua_pcall_traceback_capture_parity.py RVIM [NVIM_ORACLE]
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
local saved = debug.traceback
local function first(m) return (tostring(m):gsub('\n.*', '')) end
local function run(label, entry, code)
  debug.traceback = entry
  local ok, msg = pcall(vim.fn.luaeval, code)
  debug.traceback = saved
  out[#out + 1] = label .. ':' .. tostring(ok) .. ':' .. first(msg)
end
local before = function(e) return 'BEFORE ' .. tostring(e) end
local after = '(function() debug.traceback = function(e) return "AFTER " .. tostring(e) end; error("x", 0) end)()'
run('replaced-mid-call', before, after)
run('cleared-mid-call', before, '(function() debug.traceback = nil; error("x", 0) end)()')
run('set-mid-call-from-nil', nil, after)
run('nil-at-entry', nil, '(function() error("x", 0) end)()')
run('table-at-entry', {}, '(function() error("x", 0) end)()')
run('nil-at-entry-success', nil, '1 + 1')
run('default', saved, '(function() error("x", 0) end)()')
run('later-call-sees-replacement', before, '(function() error("x", 0) end)()')
local d = debug
local ok, msg = pcall(vim.fn.luaeval,
  '(function() _G.debug = {traceback = function(e) return "SWAP " .. tostring(e) end}; error("x", 0) end)()')
_G.debug = d
out[#out + 1] = 'debug-table-swapped:' .. tostring(ok) .. ':' .. first(msg)
ok, msg = pcall(vim.cmd, 'lua debug.traceback = function(e) return "CMDAFTER " .. tostring(e) end; error("y", 0)')
debug.traceback = saved
out[#out + 1] = 'ex-lua:' .. tostring(ok) .. ':' .. first(msg)

-- #114 non-table _G.debug parity (luaeval, :lua, v:lua, metatable __index, normal + error paths)
local function run_debug(label, dbg_val, fn_call)
  _G.debug = dbg_val
  local ok2, res = pcall(fn_call)
  _G.debug = d
  out[#out + 1] = label .. ':' .. tostring(ok2) .. ':' .. first(res)
end

run_debug('debug-nil-luaeval-ok', nil, function()
  _G._r114_side = nil
  return vim.fn.luaeval('(function() _G._r114_side = 1; return 42 end)()')
end)
out[#out + 1] = 'debug-nil-luaeval-no-side-effect:' .. tostring(_G._r114_side == nil)
run_debug('debug-nil-luaeval-err', nil, function() return vim.fn.luaeval('(function() error("x", 0) end)()') end)
run_debug('debug-nil-ex-lua-ok', nil, function()
  _G._r114_ex_side = nil
  vim.cmd('lua _G._r114_ex_side = 1')
  return _G._r114_ex_side
end)
out[#out + 1] = 'debug-nil-ex-lua-no-side-effect:' .. tostring(_G._r114_ex_side == nil)
run_debug('debug-nil-ex-lua-err', nil, function() vim.cmd('lua error("x", 0)') end)
run_debug('debug-nil-vlua-ok', nil, function() return vim.fn.eval('v:lua.tonumber("42")') end)
run_debug('debug-num-luaeval-ok', 123, function() return vim.fn.luaeval('42') end)
run_debug('debug-bool-luaeval-ok', true, function() return vim.fn.luaeval('42') end)
run_debug('debug-str-luaeval-ok', 'abc', function() return vim.fn.luaeval('42') end)
run_debug('debug-str-luaeval-err', 'abc', function() return vim.fn.luaeval('(function() error("x", 0) end)()') end)
run_debug('debug-empty-tbl-luaeval-ok', {}, function() return vim.fn.luaeval('42') end)
run_debug('debug-empty-tbl-luaeval-err', {}, function() return vim.fn.luaeval('(function() error("x", 0) end)()') end)
run_debug(
  'debug-mt-index-fn-err',
  setmetatable({}, { __index = function() return function(e) return 'MT ' .. tostring(e) end end }),
  function() return vim.fn.luaeval('(function() error("x", 0) end)()') end
)
run_debug(
  'debug-mt-index-err-ok',
  setmetatable({}, { __index = function() error('idxboom', 0) end }),
  function() return vim.fn.luaeval('42') end
)
io.stdout:write(vim.json.encode(out))
"""

EXPECTED = json.loads(r"""["replaced-mid-call:false:Vim:E5108: Lua: BEFORE x", "cleared-mid-call:false:Vim:E5108: Lua: BEFORE x", "set-mid-call-from-nil:false:Vim:E5108: Lua: error in error handling", "nil-at-entry:false:Vim:E5108: Lua: error in error handling", "table-at-entry:false:Vim:E5108: Lua: error in error handling", "nil-at-entry-success:true:2", "default:false:Vim:E5108: Lua: x", "later-call-sees-replacement:false:Vim:E5108: Lua: BEFORE x", "debug-table-swapped:false:Vim:E5108: Lua: x", "ex-lua:false:[string \"vim/_core/editor\"]:353: nvim_exec2(), line 1: Vim(lua):E5108: Lua: y", "debug-nil-luaeval-ok:false:attempt to index a nil value", "debug-nil-luaeval-no-side-effect:true", "debug-nil-luaeval-err:false:attempt to index a nil value", "debug-nil-ex-lua-ok:false:attempt to index a nil value", "debug-nil-ex-lua-no-side-effect:true", "debug-nil-ex-lua-err:false:attempt to index a nil value", "debug-nil-vlua-ok:false:attempt to index a nil value", "debug-num-luaeval-ok:false:attempt to index a number value", "debug-bool-luaeval-ok:false:attempt to index a boolean value", "debug-str-luaeval-ok:true:42", "debug-str-luaeval-err:false:Vim:E5108: Lua: error in error handling", "debug-empty-tbl-luaeval-ok:true:42", "debug-empty-tbl-luaeval-err:false:Vim:E5108: Lua: error in error handling", "debug-mt-index-fn-err:false:Vim:E5108: Lua: MT x", "debug-mt-index-err-ok:false:idxboom"]""")


CONSECUTIVE_UNWIND_CASE = r"""
local d = _G.debug
_G._r114_c1 = nil
_G._r114_c2 = nil
_G.debug = nil
local ok1, e1 = pcall(vim.cmd, 'lua _G._r114_c1 = 1')
local ok2, e2 = pcall(vim.cmd, 'lua _G._r114_c2 = 1; error("x", 0)')
local ok3, e3 = pcall(vim.api.nvim_exec2, 'lua _G._r114_c3 = 1', { output = true })
_G.debug = d
local function first(m) return (tostring(m):gsub('\n.*', '')) end
io.stdout:write(vim.json.encode({
  ok1, first(e1), _G._r114_c1 == nil,
  ok2, first(e2), _G._r114_c2 == nil,
  ok3, first(e3), _G._r114_c3 == nil,
}))
"""

EXPECTED_CONSECUTIVE = [
    False, "attempt to index a nil value", True,
    False, "attempt to index a nil value", True,
    False, "attempt to index a nil value", True,
]


def run_case(binary: str, script: str, timeout: int = 30):
    with tempfile.TemporaryDirectory(prefix="pcall-traceback-") as tmp:
        Path(tmp, "case.lua").write_text(script)
        try:
            r = subprocess.run([binary, "--clean", "--headless", "-i", "NONE", "-n", "-l", "case.lua"], env=editor_env(binary), cwd=tmp,
                               capture_output=True, text=True, timeout=timeout, stdin=subprocess.DEVNULL)
        except subprocess.TimeoutExpired:
            return f"<timeout after {timeout}s>"
        if r.returncode != 0:
            return f"<rc={r.returncode} out={r.stdout[:300]!r} err={r.stderr[:300]!r}>"
        try:
            return json.loads(r.stdout)
        except ValueError:
            return f"<no json rc={r.returncode} out={r.stdout[:300]!r} err={r.stderr[:300]!r}>"


def main() -> int:
    rvim = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim")
    got = run_case(rvim, CASE)
    ok = got == EXPECTED
    print(f"[{'OK' if ok else 'FAIL'}] rvim pcall traceback capture: {got}")
    got_consec = run_case(rvim, CONSECUTIVE_UNWIND_CASE, timeout=10)
    ok_consec = got_consec == EXPECTED_CONSECUTIVE
    print(f"[{'OK' if ok_consec else 'FAIL'}] rvim consecutive :lua unwind clean exit: {got_consec}")
    ok = ok and ok_consec
    if len(sys.argv) > 2 and Path(sys.argv[2]).exists():
        want = run_case(sys.argv[2], CASE)
        same = want == EXPECTED
        print(f"[{'OK' if same else 'FAIL'}] nvim oracle matches the expectation" + ("" if same else f": {want}"))
        ok = ok and same
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
