#!/usr/bin/env python3
"""Differential parity & scaling regression test for RS-057 (O(1) completion dedupe).

Verifies:
1. Exact parity with official Neovim on insert-mode `<C-n>` / `<C-p>` candidate
   lists, duplicate rejection, and `completeopt=menuone,fuzzy,longest` ordering.
2. Scaling guard: `<C-n>` over 12,000 distinct words vs 1,200 distinct words
   scales ~linearly (not O(n^2)).
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _mode_harness import lua_env  # noqa: E402
from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]

PARITY_LUA = r'''
local ok, err = xpcall(function()
  local out_path = vim.env.OUT_JSON
  local lines = {
    "alpha_one alpha_two alpha_three alpha_one alpha_two",
    "alpha_four alpha_five alpha_six alpha_seven alpha_three",
    "alpha_zebra alpha_ant alpha_middle alpha_four",
    "al",
  }

  local captured
  _G._cap = function()
    captured = vim.fn.complete_info({ "items", "selected" })
    return ""
  end

  local function collect(completeopt, keys)
    captured = nil
    vim.cmd("enew!")
    vim.bo.complete = "."
    vim.o.completeopt = completeopt
    vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
    vim.api.nvim_win_set_cursor(0, { #lines, 2 })
    vim.api.nvim_feedkeys("a" .. keys .. "\x12=v:lua._cap()\r\x1b", "tx", false)
    local info = captured or {}
    local words = {}
    for _, item in ipairs(info.items or {}) do
      words[#words + 1] = item.word
    end
    return { words = words, selected = info.selected }
  end

  local res = {
    ctrl_n = collect("menuone,noinsert", "\x0e"),
    ctrl_p = collect("menuone,noinsert", "\x10"),
    fuzzy_longest = collect("menuone,noinsert,fuzzy,longest", "\x0e"),
  }
  vim.fn.writefile({ vim.json.encode(res) }, out_path)
end, debug.traceback)
if not ok then
  io.stderr:write("PARITY ERROR: " .. tostring(err) .. "\n")
  vim.cmd("cq!")
end
vim.cmd("qa!")
'''

SCALING_LUA = r'''
local ok, err = xpcall(function()
  local out_path = vim.env.OUT_JSON
  local hrtime = vim.uv.hrtime

  local captured_count = 0
  _G._cap_count = function()
    captured_count = #(vim.fn.complete_info({ "items" }).items or {})
    return ""
  end

  local function measure_cn(n_words)
    captured_count = 0
    vim.cmd("enew!")
    vim.bo.complete = "."
    vim.o.completeopt = "menuone,noinsert"
    local lines = {}
    for i = 1, n_words do
      lines[i] = string.format("tok_%06d", i)
    end
    lines[#lines + 1] = "tok_"
    vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
    vim.api.nvim_win_set_cursor(0, { #lines, 4 })
    local t0 = hrtime()
    vim.api.nvim_feedkeys("a\x0e\x12=v:lua._cap_count()\r\x1b", "tx", false)
    local elapsed_ms = (hrtime() - t0) / 1e6
    return { elapsed_ms = elapsed_ms, count = captured_count }
  end

  -- Warmup
  measure_cn(200)
  local small = measure_cn(1200)
  local large = measure_cn(12000)
  vim.fn.writefile({ vim.json.encode({ small = small, large = large }) }, out_path)
end, debug.traceback)
if not ok then
  io.stderr:write("SCALING ERROR: " .. tostring(err) .. "\n")
  vim.cmd("cq!")
end
vim.cmd("qa!")
'''


def run_lua(binary: str, env: dict[str, str], script: Path, out_path: Path) -> dict:
    e = dict(env)
    e["OUT_JSON"] = str(out_path)
    proc = subprocess.run(
        [binary, "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-n", "-S", str(script)],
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
    # run_parity_verifiers.py passes the binary positionally; make test uses --bin.
    ap.add_argument("binary", nargs="?")
    ap.add_argument("--bin")
    args = ap.parse_args()
    chosen = args.bin or args.binary or os.environ.get("RVIM_BIN") or "build/reovim/bin/nvim"

    rvi_bin = str(Path(chosen).resolve())
    nvim_bin = oracle_path()

    with tempfile.TemporaryDirectory(prefix="rs057-parity-") as td_str:
        td = Path(td_str).resolve()
        parity_lua = td / "parity.lua"
        parity_lua.write_text(PARITY_LUA, encoding="utf-8")
        scaling_lua = td / "scaling.lua"
        scaling_lua.write_text(SCALING_LUA, encoding="utf-8")

        rvi_env = lua_env()
        rvi_env["VIMRUNTIME"] = str(ROOT / "runtime")

        rvi_parity = run_lua(rvi_bin, rvi_env, parity_lua, td / "rvi_parity.json")
        assert len(rvi_parity["ctrl_n"]["words"]) == 10, f"expected 10 unique words, got {rvi_parity['ctrl_n']}"

        if nvim_bin:
            nvim_parity = run_lua(nvim_bin, editor_env(nvim_bin), parity_lua, td / "nvim_parity.json")
            if rvi_parity != nvim_parity:
                print("PARITY MISMATCH:\nrvi:", rvi_parity, "\nnvim:", nvim_parity, file=sys.stderr)
                return 1

        scaling = run_lua(rvi_bin, rvi_env, scaling_lua, td / "scaling.json")
        small_ms = max(scaling["small"]["elapsed_ms"], 0.1)
        large_ms = scaling["large"]["elapsed_ms"]
        ratio = large_ms / small_ms
        assert scaling["small"]["count"] == 1200, f"small count mismatch: {scaling['small']}"
        assert scaling["large"]["count"] == 12000, f"large count mismatch: {scaling['large']}"
        # 10x more unique words: O(n^2) is ~70-100x; O(n) is ~10x (allow generous 25x CI headroom).
        assert ratio <= 25.0, (
            f"RS-057 scaling regression: 12k ({large_ms:.1f}ms) vs 1.2k ({small_ms:.1f}ms) = {ratio:.1f}x (> 25x)"
        )
        print(
            f"PASS: completion_rs057_parity_regression "
            f"(1.2k={small_ms:.1f}ms, 12k={large_ms:.1f}ms, ratio={ratio:.1f}x)"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
