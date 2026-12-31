#!/usr/bin/env python3
"""Parity regression for RS-255: a cached regex Prog must not freeze `~`.

`~` (magic) compiles the previous substitute string into the program. The RS-166
Prog cache keyed only on the pattern text, so after a later `:s` changed that
string, `/~`, search(), searchcount() and hlsearch kept matching the old text.

Checks against fixed nvim 0.12.6 results, and against `nvim` itself when present:
1. searchpos("~") after two `:s` commands (the RS-255 repro)
2. `\\v~` and match() on a fresh previous-substitute string
3. hlsearch columns for `/~` before and after the substitute string changes
4. `:s/k/~/g` (replacement `~`) followed by searchcount() of `~`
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
  local res = {}
  local function lines(l) vim.api.nvim_buf_set_lines(0, 0, -1, false, l) end
  local function hl_cols()
    local cols = {}
    for c = 1, 9 do
      if vim.fn.screenattr(1, c) ~= 0 then cols[#cols + 1] = c end
    end
    return cols
  end

  lines({ "a1 X Y b2", "foo" })
  vim.cmd("2s/foo/X/")
  vim.api.nvim_win_set_cursor(0, { 1, 0 })
  res.searchpos_x = vim.fn.searchpos("~", "cnW")
  vim.cmd("2s/X/Y/")
  vim.api.nvim_win_set_cursor(0, { 1, 0 })
  res.searchpos_y = vim.fn.searchpos("~", "cnW")
  res.match_y = vim.fn.match("zzY", "~")
  res.very_magic_y = vim.fn.match("zzY", [[\v~]])

  lines({ "a1 X Y b2", "foo" })
  vim.o.hlsearch = true
  vim.cmd("2s/foo/X/")
  vim.fn.setreg("/", "~")
  vim.cmd("let v:hlsearch = 1 | redraw!")
  res.hl_x = hl_cols()
  vim.cmd("2s/X/Y/")
  vim.fn.setreg("/", "~")
  vim.cmd("let v:hlsearch = 1 | redraw!")
  res.hl_y = hl_cols()

  lines({ "k Y k" })
  vim.cmd("s/k/~/g")
  res.sub_tilde = vim.api.nvim_buf_get_lines(0, 0, -1, false)
  res.count_tilde = vim.fn.searchcount({ pattern = "~" }).total

  vim.fn.writefile({ vim.json.encode(res) }, vim.env.OUT_JSON)
end, debug.traceback)
if not ok then
  io.stderr:write("PARITY ERROR: " .. tostring(err) .. "\n")
  vim.cmd("cq!")
end
vim.cmd("qa!")
'''

# nvim 0.12.6 results for PARITY_LUA.
EXPECTED = {
    "searchpos_x": [1, 4],
    "searchpos_y": [1, 6],
    "match_y": 2,
    "very_magic_y": 2,
    "hl_x": [4],
    "hl_y": [6],
    "sub_tilde": ["Y Y Y"],
    "count_tilde": 3,
}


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
        raise RuntimeError(f"{binary} failed rc={proc.returncode}\nstdout:\n{proc.stdout}\nstderr:\n{proc.stderr}")
    return json.loads(out_path.read_text(encoding="utf-8"))


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("bin_pos", nargs="?", help="rvim binary (positional, as run_parity_verifiers passes it)")
    ap.add_argument("--bin")
    args = ap.parse_args()
    binary = args.bin_pos or args.bin or os.environ.get("RVIM_BIN")
    if not binary:
        ap.error("rvim binary required (positional, --bin, or RVIM_BIN)")

    with tempfile.TemporaryDirectory(prefix="rs255-parity-") as td_str:
        td = Path(td_str)
        script = td / "parity.lua"
        script.write_text(PARITY_LUA, encoding="utf-8")

        rvi_env = lua_env()
        rvi_env["VIMRUNTIME"] = str(ROOT / "runtime")
        got = run_lua(str(Path(binary).resolve()), rvi_env, script, td / "rvi.json")
        failed = got != EXPECTED
        if failed:
            print(f"RS-255 MISMATCH vs nvim 0.12.6:\n  rvim: {got}\n  want: {EXPECTED}", file=sys.stderr)

        nvim_bin = oracle_path()
        if nvim_bin:
            nvim_env = editor_env(nvim_bin)
            nvim_env.pop("VIMRUNTIME", None)
            want = run_lua(nvim_bin, nvim_env, script, td / "nvim.json")
            if got != want:
                print(f"RS-255 MISMATCH vs live nvim:\n  rvim: {got}\n  nvim: {want}", file=sys.stderr)
                failed = True

    if failed:
        return 1
    print("PASS: regex_rs255_tilde_cache_parity_regression")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
