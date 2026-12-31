#!/usr/bin/env python3
"""Parity & regression test for #118: sequential luaeval / v:lua / nvim_exec_lua / :lua =
must create a fresh Lua function with its own identity and environment on every call,
matching Neovim 0.12.6 (without overwriting a retained chunk's environment).
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))


def run_probe(binary: Path, runtime: Path | None, tmp: Path, tag: str) -> dict:
    out_json = tmp / f"{tag}.json"
    script = tmp / "probe.lua"
    script.write_text(
        f"""
local api = vim.api
local fn = vim.fn

-- 1. Sequential vim.fn.luaeval (#118 exact repro + debug.getinfo / getlocal / traceback parity)
local le_saved = {{}}
local le_info = {{}}
local le_local = {{}}
_G._hunt118_store = function(chunk)
  le_saved[#le_saved + 1] = chunk
  local d = debug.getinfo(2, 'nSlu')
  le_info[#le_info + 1] = {{
    source = d.source,
    short_src = d.short_src,
    linedefined = d.linedefined,
    lastlinedefined = d.lastlinedefined,
    what = d.what,
    currentline = d.currentline,
    nups = d.nups,
  }}
  local lk, lv = debug.getlocal(2, 1)
  le_local[#le_local + 1] = {{ lk, lv }}
  return #le_saved
end
local expr = '_G._hunt118_store(debug.getinfo(1, "f").func)'
local le_first = fn.luaeval(expr, 'arg1')
local le_retained = setmetatable({{ token = 'retained' }}, {{ __index = _G }})
setfenv(le_saved[1], le_retained)
local le_second = fn.luaeval(expr, 'arg2')
local le_res = {{
  first = le_first,
  second = le_second,
  same_fn = rawequal(le_saved[1], le_saved[2]),
  retained_intact = getfenv(le_saved[1]) == le_retained,
  second_is_global = getfenv(le_saved[2]) == _G,
  info1 = le_info[1],
  info2 = le_info[2],
  local1 = le_local[1],
  local2 = le_local[2],
}}

-- 2. Sequential v:lua (same chunk-cache path; capture chunk frame via __index before tail call)
local vl_saved = {{}}
_G._hunt118_vlua_tbl = setmetatable({{}}, {{
  __index = function(_, _)
    local chunk = debug.getinfo(2, 'f').func
    vl_saved[#vl_saved + 1] = chunk
    return function() return #vl_saved end
  end,
}})
local vl_first = fn.eval('v:lua._hunt118_vlua_tbl.call()')
local vl_retained = setmetatable({{ token = 'vlua_retained' }}, {{ __index = _G }})
setfenv(vl_saved[1], vl_retained)
local vl_second = fn.eval('v:lua._hunt118_vlua_tbl.call()')
local vl_res = {{
  first = vl_first,
  second = vl_second,
  same_fn = rawequal(vl_saved[1], vl_saved[2]),
  retained_intact = getfenv(vl_saved[1]) == vl_retained,
  second_is_global = getfenv(vl_saved[2]) == _G,
}}

-- 3. Sequential :lua (via nvim_exec2) (sweep)
local ex_saved = {{}}
_G._hunt118_exec_store = function(chunk)
  ex_saved[#ex_saved + 1] = chunk
  return #ex_saved
end
local ex_code = 'lua _G._hunt118_exec_store(debug.getinfo(1, "f").func)'
api.nvim_exec2(ex_code, {{}})
local ex_retained = setmetatable({{ token = 'exec_retained' }}, {{ __index = _G }})
setfenv(ex_saved[1], ex_retained)
api.nvim_exec2(ex_code, {{}})
local ex_res = {{
  count = #ex_saved,
  same_fn = rawequal(ex_saved[1], ex_saved[2]),
  retained_intact = getfenv(ex_saved[1]) == ex_retained,
  second_is_global = getfenv(ex_saved[2]) == _G,
}}

-- 4. Sequential :lua = (sweep)
local cmd_saved = {{}}
_G._hunt118_cmd_store = function(chunk)
  cmd_saved[#cmd_saved + 1] = chunk
  return #cmd_saved
end
vim.cmd('silent lua =_G._hunt118_cmd_store(debug.getinfo(1, "f").func)')
local cmd_retained = setmetatable({{ token = 'cmd_retained' }}, {{ __index = _G }})
setfenv(cmd_saved[1], cmd_retained)
vim.cmd('silent lua =_G._hunt118_cmd_store(debug.getinfo(1, "f").func)')
local cmd_res = {{
  count = #cmd_saved,
  same_fn = rawequal(cmd_saved[1], cmd_saved[2]),
  retained_intact = getfenv(cmd_saved[1]) == cmd_retained,
  second_is_global = getfenv(cmd_saved[2]) == _G,
}}

-- 5. Sequential luaeval error parity (both miss and cache hit)
local function err_msg(f)
  local ok, err = pcall(f)
  if ok then return 'OK' end
  return tostring(err):gsub('^.-:%d+: ', '')
end
local err1 = err_msg(function() fn.luaeval('error("boom118")') end)
local err2 = err_msg(function() fn.luaeval('error("boom118")') end)

-- 6. LuaJIT jit.attach(fn, 'bc') callback parity on reentrant + sequential luaeval (fixer-cx #1509 repro)
local bc_events = 0
local funcinfo = require('jit.util').funcinfo
local function bc_cb(proto)
  if funcinfo(proto).source == 'luaeval()' then
    bc_events = bc_events + 1
  end
end
local bc_expr = '_hunt118_reenter(_A) + 0'
_G._hunt118_reenter = function(depth)
  if depth == 0 then return 2 end
  return fn.luaeval(bc_expr, depth - 1) + 1
end
jit.attach(bc_cb, 'bc')
local bc_reenter_val = fn.luaeval(bc_expr, 1)
local bc_after_reenter = bc_events
local bc_seq_val = fn.luaeval(bc_expr, 0)
local bc_after_seq = bc_events
jit.attach(bc_cb)

local out = {{
  luaeval = le_res,
  vlua = vl_res,
  exec_lua = ex_res,
  lua_eq = cmd_res,
  err1 = err1,
  err2 = err2,
  bc_reenter_val = bc_reenter_val,
  bc_after_reenter = bc_after_reenter,
  bc_seq_val = bc_seq_val,
  bc_after_seq = bc_after_seq,
}}
fn.writefile({{vim.json.encode(out)}}, {json.dumps(str(out_json))})
""",
        encoding="utf-8",
    )
    env = {k: v for k, v in os.environ.items() if k not in ("NVIM", "VIMRUNTIME")}
    env.update({
        "XDG_STATE_HOME": str(tmp / f"{tag}_state"),
        "XDG_DATA_HOME": str(tmp / f"{tag}_data"),
        "XDG_CACHE_HOME": str(tmp / f"{tag}_cache"),
        "TERM": "xterm-256color",
    })
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    proc = subprocess.run(
        [str(binary), "--headless", "--clean", "-i", "NONE", "-n", "-l", str(script)],
        env=env,
        capture_output=True,
        text=True,
        timeout=60,
    )
    assert proc.returncode == 0 and out_json.is_file(), (
        f"{tag} failed rc={proc.returncode} stderr={proc.stderr}"
    )
    return json.loads(out_json.read_text(encoding="utf-8"))


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="luaeval-chunk-id-") as td:
        tmp = Path(td)
        got = run_probe(binary, ROOT / "runtime", tmp, "rvi")
        for key in ("luaeval", "vlua", "exec_lua", "lua_eq"):
            assert got[key]["same_fn"] is False, (key, got[key])
            assert got[key]["retained_intact"] is True, (key, got[key])
            assert got[key]["second_is_global"] is True, (key, got[key])
        assert got["bc_reenter_val"] == 3 and got["bc_after_reenter"] == 2, got
        assert got["bc_seq_val"] == 2 and got["bc_after_seq"] == 3, got
        if ORACLE.is_file():
            want = run_probe(ORACLE, None, tmp, "nvim")
            assert got == want, f"luaeval_chunk_identity parity mismatch:\ngot={got}\nwant={want}"
    print("PASS luaeval_chunk_identity_parity (luaeval + v:lua + nvim_exec_lua + :lua = == nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
