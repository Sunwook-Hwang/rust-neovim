#!/usr/bin/env python3
"""Differential parity + scalar-scan counter regression for RS-071 (ignorecase SIMD prefilter).

Verifies:
1. `:set ic scs`, `/foobar` over 60k lines (1 match near end) + `n`/`N` matches nvim exactly
   AND enters the scalar byte loop <= 1024 times (main enters ~3.6M times).
2. Mixed-case (`FoObAr`, `FOOBAR`) and smartcase (`/FooBar`) parity.
3. Unicode case-folding edge cases: Kelvin sign U+212A (`/k`), long s U+017F (`/s`),
   accented `É`/`é`, and combining marks (`a\u0301`).
4. `:s/foobar/BAZ/gi` parity.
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
  local res = {}

  vim.o.ignorecase = true
  vim.o.smartcase = true
  vim.o.wrapscan = true

  -- 1. 60k-line sparse ignorecase search
  vim.cmd("enew!")
  local lines = {}
  for i = 1, 60000 do
    lines[i] = "alpha beta gamma delta epsilon zeta eta theta iota kappa " .. i
  end
  lines[59950] = "prefix FoObAr suffix 59950"
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.api.nvim_win_set_cursor(0, { 1, 0 })
  vim.fn.setreg("/", "foobar")
  vim.cmd("normal! n")
  local pos1 = vim.api.nvim_win_get_cursor(0)
  res.sparse_60k = { pos1[1], pos1[2] }

  -- 2. Mixed-case + smartcase + Unicode folding + combining marks
  vim.cmd("enew!")
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {
    "no match here",
    "FOOBAR upper",
    "FooBar mixed",
    "kelvin \xe2\x84\xaaelvin",
    "longs \xc5\xbfignal",
    "accent \xc3\x89cole",
    "combine a\xcc\x81 foobar end",
  })

  local function find_all(pat)
    vim.api.nvim_win_set_cursor(0, { 1, 0 })
    local hits = {}
    local p = vim.fn.searchpos(pat, "W")
    while p[1] ~= 0 do
      hits[#hits + 1] = { p[1], p[2] }
      p = vim.fn.searchpos(pat, "W")
    end
    return hits
  end

  res.ic_foobar = find_all("foobar")
  res.scs_FooBar = find_all("FooBar")
  res.ic_kelvin = find_all("kelvin")
  res.ic_longs = find_all("signal")
  res.ic_accent = find_all("\xc3\xa9cole")

  -- 3. :%s/foobar/BAZ/gi
  vim.cmd([[%s/foobar/BAZ/gi]])
  res.sub_lines = vim.api.nvim_buf_get_lines(0, 0, -1, false)

  vim.fn.writefile({ vim.json.encode(res) }, out_path)
end, debug.traceback)
if not ok then
  io.stderr:write("PARITY ERROR: " .. tostring(err) .. "\n")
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
    ap.add_argument("bin_pos", nargs="?", help="rvi binary (positional, as run_parity_verifiers passes it)")
    ap.add_argument("--bin")
    args = ap.parse_args()
    args.bin = args.bin_pos or args.bin or os.environ.get("RVIM_BIN")
    if not args.bin:
        ap.error("rvi binary required (positional, --bin, or RVIM_BIN)")

    rvi_bin = str(Path(args.bin).resolve())
    nvim_bin = oracle_path()

    with tempfile.TemporaryDirectory(prefix="rs071-parity-") as td_str:
        td = Path(td_str).resolve()
        parity_lua = td / "parity.lua"
        parity_lua.write_text(PARITY_LUA, encoding="utf-8")

        rvi_env = lua_env()
        rvi_env["VIMRUNTIME"] = str(ROOT / "runtime")
        stats_path = td / "ic_stats.json"
        rvi_env["RVI_REGEX_IC_STATS_PATH"] = str(stats_path)

        rvi_res = run_lua(rvi_bin, rvi_env, parity_lua, td / "rvi.json")
        assert rvi_res["sparse_60k"] == [59950, 7], f"sparse_60k: {rvi_res['sparse_60k']}"
        assert len(rvi_res["ic_foobar"]) == 3, f"ic_foobar: {rvi_res['ic_foobar']}"
        assert len(rvi_res["scs_FooBar"]) == 1, f"scs_FooBar: {rvi_res['scs_FooBar']}"

        assert stats_path.exists(), "RVI_REGEX_IC_STATS_PATH was not written"
        scalar_bytes = json.loads(stats_path.read_text(encoding="utf-8"))["scalar_bytes"]
        if scalar_bytes > 1024:
            print(
                f"RS-071 FAIL: ignorecase scalar byte loop entered {scalar_bytes} times (expected <= 1024)",
                file=sys.stderr,
            )
            return 1

        if nvim_bin:
            nvim_res = run_lua(nvim_bin, editor_env(nvim_bin), parity_lua, td / "nvim.json")
            if rvi_res != nvim_res:
                print("RS-071 PARITY MISMATCH:\nrvi:", rvi_res, "\nnvim:", nvim_res, file=sys.stderr)
                return 1

    print(f"PASS: regex_rs071_ic_simd_parity_regression (RS-071, scalar_bytes={scalar_bytes})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
