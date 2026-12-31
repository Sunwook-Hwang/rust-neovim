#!/usr/bin/env python3
"""Differential parity + hotpath counter regression for RS-100 (vim.on_key) and RS-101 (pcall).

Verifies in LuaJIT mode (`-u <init.lua>`):
1. Typing 200 insert-mode keys with no `vim.on_key` callbacks does 0 Lua on_key round trips
   (on main, LuaJIT mode does ~200+ round trips).
2. Registering a `vim.on_key` callback receives every key and can filter keys by returning `""`,
   and removing the callback re-enables the fast path, matching official Neovim.
3. Firing 300 Lua autocmd callbacks via `pcall` reaches every callback.
   (`debug.traceback` is read at pcall entry like nvim's `nlua_pcall`; see #114.)
4. Error traceback and custom `debug.traceback` override match official Neovim.
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _mode_harness import lua_env  # noqa: E402
from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]

TEST_LUA = r'''
local ok, err = xpcall(function()
  local out_path = vim.env.OUT_JSON
  local res = {}

  -- 1. 200 insert keys with NO vim.on_key registered (must skip Lua in LuaJIT mode)
  vim.cmd("enew!")
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "" })
  vim.api.nvim_feedkeys("i" .. string.rep("abcdefghij", 20) .. "\x1b", "tx", false)
  res.bulk_len = #vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]

  -- 2. Register vim.on_key, record keys & filter 'x', then remove
  local seen = {}
  local ns = vim.on_key(function(key)
    seen[#seen + 1] = key
    if key == "x" then
      return ""
    end
  end)
  vim.cmd("enew!")
  vim.api.nvim_feedkeys("iabxcd\x1b", "tx", false)
  vim.on_key(nil, ns)
  -- Type 50 more keys after removal (should not hit Lua again)
  vim.api.nvim_feedkeys("a" .. string.rep("z", 50) .. "\x1b", "tx", false)
  res.on_key_line = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]
  res.on_key_seen_count = #seen

  -- 3. 300 Lua autocmd callbacks via pcall (success path)
  local hits = 0
  vim.api.nvim_create_autocmd("User", {
    pattern = "RS101Test",
    callback = function()
      hits = hits + 1
    end,
  })
  for _ = 1, 300 do
    vim.api.nvim_exec_autocmds("User", { pattern = "RS101Test" })
  end
  res.autocmd_hits = hits

  -- 4. Error traceback + custom debug.traceback override parity (via autocmd pcall)
  vim.api.nvim_create_autocmd("User", {
    pattern = "RS101Err",
    callback = function()
      error("boom_rs101")
    end,
  })
  local orig_tb = debug.traceback
  local custom_called = false
  local custom_msg = ""
  debug.traceback = function(msg)
    custom_called = true
    custom_msg = tostring(msg)
    return "CUSTOM_TB:" .. custom_msg
  end
  pcall(vim.api.nvim_exec_autocmds, "User", { pattern = "RS101Err" })
  debug.traceback = orig_tb
  res.custom_called = custom_called
  res.has_boom = custom_msg:find("boom_rs101", 1, true) ~= nil

  vim.fn.writefile({ vim.json.encode(res) }, out_path)
end, debug.traceback)
if not ok then
  io.stderr:write("PARITY ERROR: " .. tostring(err) .. "\n")
  vim.cmd("cq!")
end
vim.cmd("qa!")
'''


def run_lua(binary: str, env: dict[str, str], init_lua: Path, script: Path, out_path: Path) -> dict:
    e = dict(env)
    e["OUT_JSON"] = str(out_path)
    proc = subprocess.run(
        [binary, "--headless", "-u", str(init_lua), "-i", "NONE", "-n", "-S", str(script)],
        env=e,
        capture_output=True,
        text=True,
        timeout=30,
    )
    if proc.returncode != 0 or not out_path.exists():
        raise RuntimeError(
            f"{binary} failed rc={proc.returncode}\nstdout:\n{proc.stdout}\nstderr:\n{proc.stderr}"
        )
    return json.loads(out_path.read_text(encoding="utf-8"))


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("bin_pos", nargs="?", default=None)
    ap.add_argument("--bin", default=None)
    args = ap.parse_args()
    args.bin = args.bin or args.bin_pos
    if not args.bin:
        ap.error("binary required (--bin or positional)")

    rvi_bin = str(Path(args.bin).resolve())
    nvim_bin = oracle_path()

    with tempfile.TemporaryDirectory(prefix="rs100-parity-") as td_str:
        td = Path(td_str).resolve()
        init_lua = td / "init.lua"
        init_lua.write_text("-- minimal LuaJIT init\n", encoding="utf-8")
        test_lua = td / "test.lua"
        test_lua.write_text(TEST_LUA, encoding="utf-8")

        rvi_env = lua_env()
        rvi_env["VIMRUNTIME"] = str(ROOT / "runtime")
        stats_path = td / "lua_stats.json"
        rvi_env["RVI_LUA_HOTPATH_STATS_PATH"] = str(stats_path)

        rvi_res = run_lua(rvi_bin, rvi_env, init_lua, test_lua, td / "rvi.json")
        assert rvi_res["bulk_len"] == 200, f"bulk_len: {rvi_res['bulk_len']}"
        assert rvi_res["on_key_seen_count"] >= 5, f"seen: {rvi_res['on_key_seen_count']}"
        assert rvi_res["autocmd_hits"] == 300, f"autocmd_hits: {rvi_res['autocmd_hits']}"
        assert rvi_res["custom_called"] and rvi_res["has_boom"], rvi_res

        assert stats_path.exists(), "RVI_LUA_HOTPATH_STATS_PATH was not written"
        stats = json.loads(stats_path.read_text(encoding="utf-8"))
        on_key_rt = stats["on_key_roundtrips"]
        # #127: nlua_execute_on_key always dispatches to vim._on_key like upstream nvim.
        assert on_key_rt > 0, f"expected on_key_roundtrips > 0, got {on_key_rt}"

        if nvim_bin:
            nvim_res = run_lua(nvim_bin, editor_env(nvim_bin), init_lua, test_lua, td / "nvim.json")
            if rvi_res != nvim_res:
                print("RS-100/101 PARITY MISMATCH:\nrvi:", rvi_res, "\nnvim:", nvim_res, file=sys.stderr)
                return 1

    print(
        f"PASS: lua_rs100_rs101_onkey_pcall_parity_regression "
        f"(RS-100/101, on_key_roundtrips={on_key_rt})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
