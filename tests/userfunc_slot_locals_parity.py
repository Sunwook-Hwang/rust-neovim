#!/usr/bin/env python3
"""RS-044 stage 2a: user functions with slot locals match Neovim, errors included.

Each probe function stays inside the pre-parsed expression subset (literals, locals,
a: parameters, v:count/v:lnum/v:version, arithmetic, `..`, comparisons, `&&`/`||`,
leaders, `:let` with `=`/`+=`/`-=`/`*=`/`/=`/`%=`/`.=`). The probe records each result,
or the error a Lua pcall sees, and must match Neovim 0.12.6. On rvi the
stats file must also show the probe calls ran with slot locals.
"""

from __future__ import annotations

# mode: bare --clean (Lua defaults)

import json
import os
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

LUA_PROBE = r"""
vim.cmd([[
  function! SlotArith(a, b, k)
    let x = (a:a + a:b) * 2 - 3
    let x += 5
    let x -= 1
    let x *= 3
    let r = x % 4
    let r %= 3
    let q = x / 4
    let q /= 2
    if a:k == 0
      return q
    elseif a:k == 1
      return r
    elseif a:k == 2
      return -a:a % 3
    elseif a:k == 3
      return 10 / 0
    elseif a:k == 4
      return -10 / 0
    elseif a:k == 5
      return 0 / 0
    elseif a:k == 6
      return 10 % 0
    elseif a:k == 7
      return 9223372036854775807 + 1
    elseif a:k == 8
      return +'12' - -'3'
    elseif a:k == 9
      return !0 + !'x' * 10 + - -4 * 100
    endif
    return x
  endfunction

  function! SlotStrings(s, k)
    let s = 'it''s' .. "\t\"q\"\n" .. a:s
    let s .= '!'
    let t = a:s
    let t ..= 7
    if a:k == 0
      return s
    elseif a:k == 1
      return t
    elseif a:k == 2
      return ('ab' < 'b') + ('B' ==# 'b') * 2 + ('B' ==? 'b') * 4 + ('B' == 'b') * 8
    elseif a:k == 3
      return ('10' == 10) + ('x' =~ 'X') * 2 + ('x' =~? 'X') * 4 + ('abc' !~ 'b') * 8
    endif
    return a:s .. 'x'
  endfunction

  function! SlotLogic(a, k)
    let hit = 0
    if 0
      let never = 1
    endif
    if a:a > 0 && a:a < 10 || a:a == -1
      let hit = 1
    elseif !(a:a != 20)
      let hit = 2
    endif
    let i = 0
    let acc = 0
    while i < 5 && acc < 100
      let i += 1
      let acc = acc * 2 + i
    endwhile
    if a:k == 0
      return hit * 1000 + acc
    elseif a:k == 1
      return (0 && never) + (1 || never) * 2
    endif
    return (v:count >= 0) + (v:count1 > 0) * 2 + (v:version > 800) * 4 + v:lnum * 8
  endfunction

  function! SlotTypes(f, l, d, l2, k)
    let f = a:f + 1
    let ll = a:l + a:l2
    let m = a:l
    let m += a:l2
    if a:k == 0
      return f
    elseif a:k == 1
      return a:f * 2 > 2
    elseif a:k == 2
      return ll
    elseif a:k == 3
      return m == a:l
    elseif a:k == 4
      return a:d == a:d
    endif
    return m
  endfunction

  function! SlotUndef(a)
    if a:a
      let x = 1
    endif
    return x
  endfunction

  function! SlotUndefOp(a)
    if a:a
      let y = 1
    endif
    let y += 1
    return 5
  endfunction

  function! SlotBadNum(l) abort
    let x = a:l + 1
    return 7
  endfunction

  function! SlotBadCond(l)
    if a:l
      return 1
    endif
    return 2
  endfunction

  function! SlotBadCmp(l)
    return a:l == 1
  endfunction

  function! SlotBadLet(d)
    let x = a:d
    let x += 1
    return x
  endfunction

  function! SlotFuncref(fn)
    let f = a:fn
    return 3
  endfunction

  function! SlotTry(a)
    let saved = a:a
    try
      let saved = saved * 10
      return saved + 1
    finally
      let saved = 0
    endtry
  endfunction
]])

local calls = 0
local function probe(name, ...)
  calls = calls + 1
  local ok, res = pcall(vim.fn[name], ...)
  if ok then
    return { ok = true, value = res }
  end
  return { ok = false, err = (tostring(res):gsub('^.-(E%d+)', '%1')) }
end

local res = {}
for k = 0, 10 do
  table.insert(res, probe('SlotArith', 4, 3, k))
  table.insert(res, probe('SlotArith', -7, 0, k))
end
for k = 0, 4 do
  table.insert(res, probe('SlotStrings', 'tail', k))
  table.insert(res, probe('SlotStrings', 42, k))
  table.insert(res, probe('SlotLogic', ({ 5, 20, -1, 0, 30 })[k + 1], k % 3))
end
local shared = { 1, 2 }
for k = 0, 5 do
  table.insert(res, probe('SlotTypes', 1.5, shared, { k = 1 }, { 9 }, k))
end
table.insert(res, shared)
for _, c in ipairs({
  { 'SlotUndef', 1 }, { 'SlotUndef', 0 }, { 'SlotUndefOp', 0 }, { 'SlotBadNum', { 1 } },
  { 'SlotBadCond', { 1 } }, { 'SlotBadCmp', { 1 } }, { 'SlotBadLet', { k = 1 } },
  { 'SlotFuncref', vim.fn['function']('tr') }, { 'SlotTry', 4 }, { 'SlotTry', 0 },
}) do
  table.insert(res, probe(c[1], c[2]))
end
table.insert(res, calls)

local f = assert(io.open(vim.env.PROBE_OUT, 'w'))
f:write(vim.json.encode(res))
f:close()
vim.cmd('qa!')
"""


def run_probe(binary: str, tmpdir: str, label: str, stats: bool) -> tuple[list, dict | None]:
    lua_path = os.path.join(tmpdir, f"probe_{label}.lua")
    out_path = os.path.join(tmpdir, f"out_{label}.json")
    stats_path = os.path.join(tmpdir, f"stats_{label}.json")
    with open(lua_path, "w", encoding="utf-8") as f:
        f.write(LUA_PROBE)
    env = editor_env(binary)
    env["PROBE_OUT"] = out_path
    if stats:
        env["RVI_USERFUNC_STATS_PATH"] = stats_path
    proc = subprocess.run(
        [binary, "--clean", "--headless", "-u", "NONE", "-S", lua_path],
        env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=60,
    )
    if proc.returncode != 0 or not os.path.exists(out_path):
        raise AssertionError(f"{label} exited {proc.returncode}\n{proc.stdout}\n{proc.stderr}")
    with open(out_path, encoding="utf-8") as f:
        res = json.load(f)
    counters = None
    if stats and os.path.exists(stats_path):
        with open(stats_path, encoding="utf-8") as f:
            counters = json.load(f)
    return res, counters


def main() -> int:
    rvi_bin = sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim"
    ref_bin = pinned_nvim()
    if not ref_bin.is_file():
        print("FAIL: reference nvim not found", file=sys.stderr)
        return 1
    with tempfile.TemporaryDirectory(prefix="userfunc-slots-") as tmpdir:
        rvi, stats = run_probe(rvi_bin, tmpdir, "rvi", stats=True)
        ref, _ = run_probe(ref_bin, tmpdir, "nvim", stats=False)

    failed = False
    for i, (got, want) in enumerate(zip(rvi, ref)):
        if got != want:
            print(f"FAIL: probe {i}\n  rvi:  {got}\n  nvim: {want}", file=sys.stderr)
            failed = True
    if len(rvi) != len(ref):
        print(f"FAIL: {len(rvi)} rvi results vs {len(ref)} nvim results", file=sys.stderr)
        failed = True
    calls = rvi[-1]
    if not stats or stats.get("slot_calls", 0) < calls:
        print(f"FAIL: expected slot_calls >= {calls}, got {stats}", file=sys.stderr)
        failed = True
    if failed:
        return 1
    print(f"PASS userfunc_slot_locals_parity: {len(ref)} results match nvim, stats={stats}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
