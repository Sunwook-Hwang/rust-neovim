#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for Bug #48:
uv_tcp:close_reset() lifecycle, GC cleanup, callback preservation, and already-closing guard.
"""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

PROBE = r"""
local uv = vim.uv

local function count_luv_handles()
  local reg = debug.getregistry()
  local t = reg.LUV_HANDLES
  if type(t) ~= "table" then return -1 end
  local n = 0
  for _ in pairs(t) do n = n + 1 end
  return n
end

local function full_gc()
  collectgarbage("collect")
  collectgarbage("collect")
end

local function make_pair()
  local srv = uv.new_tcp()
  assert(srv:bind("127.0.0.1", 0))
  local port = srv:getsockname().port
  local accepted
  assert(srv:listen(16, function()
    accepted = uv.new_tcp()
    srv:accept(accepted)
  end))
  local cli = uv.new_tcp()
  local connected = false
  assert(cli:connect("127.0.0.1", port, function() connected = true end))
  assert(vim.wait(2000, function() return connected and accepted ~= nil end))
  return srv, cli, accepted
end

local out = {}

-- 1. Connected close_reset(cb): callback runs and userdata is GC'd
do
  local weak = setmetatable({}, { __mode = "v" })
  local closed = false
  do
    local srv, cli, accepted = make_pair()
    weak[1] = cli
    local rc = cli:close_reset(function() closed = true end)
    out.connected_cb_rc = rc
    assert(vim.wait(2000, function() return closed end))
    accepted:close()
    srv:close()
    uv.run("nowait")
  end
  full_gc()
  out.connected_cb_closed = closed
  out.connected_cb_gc = (weak[1] == nil)
end

-- 2. Connected close_reset() without callback: userdata is GC'd
do
  local weak = setmetatable({}, { __mode = "v" })
  do
    local srv, cli, accepted = make_pair()
    weak[1] = cli
    local rc = cli:close_reset()
    out.connected_nocb_rc = rc
    accepted:close()
    srv:close()
    vim.wait(200, function() return cli:is_closing() == false end)
    uv.run("nowait")
  end
  full_gc()
  out.connected_nocb_gc = (weak[1] == nil)
end

-- 3. Already-closing close(cb1) + close_reset(cb2): returns nil/EBADF, cb1 runs, cb2 never runs
do
  local cb1, cb2 = false, false
  local srv, cli, accepted = make_pair()
  cli:close(function() cb1 = true end)
  local r, _, ename = cli:close_reset(function() cb2 = true end)
  assert(vim.wait(2000, function() return cb1 end))
  accepted:close()
  srv:close()
  uv.run("nowait")
  out.already_closing_r_nil = (r == nil)
  out.already_closing_ename = ename
  out.already_closing_cb1 = cb1
  out.already_closing_cb2 = cb2
end

-- 4. Unconnected close_reset(cb3) fails with EBADF and does NOT install cb3 for later close()
do
  local weak = setmetatable({}, { __mode = "v" })
  local cb3 = false
  do
    local t = uv.new_tcp()
    weak[1] = t
    local r, _, ename = t:close_reset(function() cb3 = true end)
    out.unconn_r_nil = (r == nil)
    out.unconn_ename = ename
    t:close()
    uv.run("nowait")
  end
  full_gc()
  out.unconn_cb3 = cb3
  out.unconn_gc = (weak[1] == nil)
end

-- 5. Double close_reset(): first succeeds (0), second returns nil/EBADF
do
  local srv, cli, accepted = make_pair()
  local r1 = cli:close_reset()
  local r2, _, ename2 = cli:close_reset()
  accepted:close()
  srv:close()
  uv.run("nowait")
  out.double_r1 = r1
  out.double_r2_nil = (r2 == nil)
  out.double_ename2 = ename2
end

-- 6. Invalid callback raises argument error
do
  local t = uv.new_tcp()
  local ok, err = pcall(function() return t:close_reset(123) end)
  t:close()
  uv.run("nowait")
  out.bad_cb_ok = ok
  out.bad_cb_has_arg2 = (type(err) == "string" and err:find("bad argument #2", 1, true) ~= nil)
end

-- 7. Repeated 20x connect + close_reset stress loop: zero handle leaks
do
  full_gc()
  local base_handles = count_luv_handles()
  local weak = setmetatable({}, { __mode = "v" })
  for i = 1, 20 do
    local closed = false
    local srv, cli, accepted = make_pair()
    weak[i] = cli
    assert(cli:close_reset(function() closed = true end) == 0)
    assert(vim.wait(2000, function() return closed end))
    accepted:close()
    srv:close()
    uv.run("nowait")
  end
  full_gc()
  local remaining = 0
  for i = 1, 20 do
    if weak[i] ~= nil then remaining = remaining + 1 end
  end
  out.stress_weak_remaining = remaining
  out.stress_handles_leaked = (count_luv_handles() - base_handles)
end

io.stdout:write(vim.json.encode(out) .. "\n")
"""


def run_probe(binary: Path, is_rvim: bool) -> dict:
    env = editor_env(binary)
    if is_rvim:
        env["VIMRUNTIME"] = str(ROOT / "runtime")
    with tempfile.NamedTemporaryFile("w", suffix=".lua", delete=False) as tf:
        tf.write(PROBE)
        script = tf.name
    try:
        p = subprocess.run(
            [str(binary), "--headless", "--clean", "-u", "NONE", "-l", script],
            capture_output=True,
            text=True,
            timeout=20,
            env=env,
        )
    finally:
        os.unlink(script)
    if p.returncode != 0:
        raise RuntimeError(
            f"{binary} failed rc={p.returncode}\nstdout={p.stdout}\nstderr={p.stderr}"
        )
    line = (p.stdout.strip() or p.stderr.strip()).splitlines()[-1]
    return json.loads(line)


def main() -> int:
    if len(sys.argv) < 2:
        print(f"usage: {sys.argv[0]} <rvim-binary>", file=sys.stderr)
        return 2
    cand_bin = Path(sys.argv[1])
    cand = run_probe(cand_bin, is_rvim=True)

    expected = {
        "connected_cb_rc": 0,
        "connected_cb_closed": True,
        "connected_cb_gc": True,
        "connected_nocb_rc": 0,
        "connected_nocb_gc": True,
        "already_closing_r_nil": True,
        "already_closing_ename": "EBADF",
        "already_closing_cb1": True,
        "already_closing_cb2": False,
        "unconn_r_nil": True,
        "unconn_ename": "EBADF",
        "unconn_cb3": False,
        "unconn_gc": True,
        "double_r1": 0,
        "double_r2_nil": True,
        "double_ename2": "EBADF",
        "bad_cb_ok": False,
        "bad_cb_has_arg2": True,
        "stress_weak_remaining": 0,
        "stress_handles_leaked": 0,
    }

    if cand != expected:
        print("FAIL luv_tcp_close_reset_parity_bug48 (candidate != expected)")
        for k in sorted(expected):
            if cand.get(k) != expected[k]:
                print(f"  {k}: cand={cand.get(k)!r} expected={expected[k]!r}")
        return 1

    if ORACLE.is_file():
        oracle = run_probe(ORACLE, is_rvim=False)
        if cand != oracle:
            print("FAIL luv_tcp_close_reset_parity_bug48 (candidate != nvim-0.12.6)")
            for k in sorted(set(cand) | set(oracle)):
                if cand.get(k) != oracle.get(k):
                    print(f"  {k}: cand={cand.get(k)!r} oracle={oracle.get(k)!r}")
            return 1

    print(f"PASS luv_tcp_close_reset_parity_bug48 ({len(expected)}/{len(expected)} checks)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
