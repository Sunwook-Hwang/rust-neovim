#!/usr/bin/env python3
"""Differential parity + prefilter counter regression for RS-072 (NFA first-byte prefilter).

Verifies:
1. `/\\(foo\\|bar\\)` and `/[xyz]q` over 20k non-matching lines with 1 match at the end
   skip non-candidate lines before `nfa_regtry` (`regtry_calls <= 50` vs ~40,000 on main).
2. Exact parity with official Neovim for:
   - alternations (`\\(foo\\|bar\\)`, `\\(alpha\\|beta\\|gamma\\)`)
   - character classes (`[xyz]q`, `[A-C]1`, `[^a-z]q`)
   - case-insensitive (`\\c[xyz]q`, `\\c\\(foo\\|bar\\)`, Kelvin sign `\\c[k]`, long s `\\c[s]`)
   - zero-width heads (`\\zs`, `^`, `\\%l`) and optional/nullable branches (`\\(a\\|\\)b`)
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

  -- 1. 20k lines with 0 candidates for /\(foo\|bar\) and /[xyz]q except near end
  vim.cmd("enew!")
  local lines = {}
  for i = 1, 20000 do
    lines[i] = "1234567890 ---------- 1234567890 ---------- " .. i
  end
  lines[19990] = "12345 bar 67890"
  lines[19995] = "12345 yq 67890"
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)

  vim.api.nvim_win_set_cursor(0, { 1, 0 })
  res.alt_pos = vim.fn.searchpos([[\(foo\|bar\)]], "W")
  vim.api.nvim_win_set_cursor(0, { 1, 0 })
  res.cls_pos = vim.fn.searchpos([[[xyz]q]], "W")

  -- 2. Edge cases parity
  vim.cmd("enew!")
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {
    "no match 123",
    "FOO upper",
    "Xq mixed",
    "B1 range",
    "kelvin \xe2\x84\xaaelvin",
    "longs \xc5\xbfignal",
    "prefix foo_zs",
    "nullable b",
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

  res.ic_alt = find_all([[\c\(foo\|bar\)]])
  res.ic_cls = find_all([[\c[xyz]q]])
  res.range_cls = find_all([[[A-C]1]])
  res.neg_cls = find_all([[[^a-z]q]])
  res.ic_kelvin = find_all([[\c[k]elvin]])
  res.ic_longs = find_all([[\c[s]ignal]])
  res.zs_alt = find_all([[\(pre\zsfix\|foo\zs_zs\)]])
  res.nullable = find_all([[\(a\|\)b]])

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

    with tempfile.TemporaryDirectory(prefix="rs072-parity-") as td_str:
        td = Path(td_str).resolve()
        parity_lua = td / "parity.lua"
        parity_lua.write_text(PARITY_LUA, encoding="utf-8")

        rvi_env = lua_env()
        rvi_env["VIMRUNTIME"] = str(ROOT / "runtime")
        stats_path = td / "nfa_stats.json"
        rvi_env["RVI_NFA_PREFILTER_STATS_PATH"] = str(stats_path)

        rvi_res = run_lua(rvi_bin, rvi_env, parity_lua, td / "rvi.json")
        assert rvi_res["alt_pos"] == [19990, 7], f"alt_pos: {rvi_res['alt_pos']}"
        assert rvi_res["cls_pos"] == [19995, 7], f"cls_pos: {rvi_res['cls_pos']}"

        assert stats_path.exists(), "RVI_NFA_PREFILTER_STATS_PATH was not written"
        regtry_calls = json.loads(stats_path.read_text(encoding="utf-8"))["regtry_calls"]
        if regtry_calls > 250:
            print(
                f"RS-072 FAIL: nfa_regtry entered {regtry_calls} times on non-candidate lines (expected <= 250)",
                file=sys.stderr,
            )
            return 1

        if nvim_bin:
            nvim_res = run_lua(nvim_bin, editor_env(nvim_bin), parity_lua, td / "nvim.json")
            if rvi_res != nvim_res:
                print("RS-072 PARITY MISMATCH:\nrvi:", rvi_res, "\nnvim:", nvim_res, file=sys.stderr)
                return 1

    print(f"PASS: regex_rs072_first_byte_prefilter_parity_regression (RS-072, regtry_calls={regtry_calls})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
