#!/usr/bin/env python3
"""Differential parity regression test for RS-166 (shared compiled regex Prog cache).

Closes RS-166, RS-068 (hlsearch), RS-069 (searchit/searchpair), RS-156 (Vimscript
regex builtins), and RS-198 (formatlistpat).

Verifies exact parity with official Neovim across:
1. Search + hlsearch + n + * + :%s
2. search() and searchpair() repeated loops
3. Vimscript regex builtins: split, match, matchstr, substitute, =~
4. 'formatlistpat' formatting (gq)
5. Cache-key edge cases: &cpoptions 'l' flag, &regexpengine 1 vs 2,
   multiline had_eol (:%s/\\n/...), and recursive substitute() (in_use reentrancy).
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

  -- 1. Search, hlsearch, n, *, :%s
  vim.cmd("enew!")
  vim.o.hlsearch = true
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {
    "alpha foo beta",
    "gamma foo delta foo",
    "epsilon bar foo",
  })
  vim.api.nvim_win_set_cursor(0, { 1, 0 })
  vim.cmd("silent /foo")
  vim.cmd("redraw")
  local pos1 = vim.api.nvim_win_get_cursor(0)
  vim.cmd("normal! n")
  vim.cmd("redraw")
  local pos2 = vim.api.nvim_win_get_cursor(0)
  vim.cmd("normal! n")
  vim.cmd("redraw")
  local pos3 = vim.api.nvim_win_get_cursor(0)
  vim.cmd("%s/foo/FOO/g")
  res.search_sub = {
    pos = { pos1, pos2, pos3 },
    lines = vim.api.nvim_buf_get_lines(0, 0, -1, false),
  }

  -- 2. search() and searchpair() loops
  vim.cmd("enew!")
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {
    "function f()",
    "  if a then",
    "    return (1 + (2 + 3))",
    "  end",
    "end",
  })
  vim.api.nvim_win_set_cursor(0, { 3, 11 })
  local pairs_out = {}
  for _ = 1, 100 do
    pairs_out[#pairs_out + 1] = vim.fn.searchpair("(", "", ")", "bnW")
  end
  local search_out = {}
  for _ = 1, 100 do
    search_out[#search_out + 1] = vim.fn.search("\\<end\\>", "nW")
  end
  res.search_loops = { pairs = pairs_out[100], search = search_out[100] }

  -- 3. Vimscript regex builtins (RS-156)
  local pat = [[\v(alpha|beta|gamma)_\d+\s+\zs\w+]]
  local builtins = {}
  for _ = 1, 100 do
    builtins[#builtins + 1] = vim.fn.matchstr("beta_42   target_word", pat)
  end
  res.builtins = {
    matchstr = builtins[100],
    match = vim.fn.match("alpha_7  hello", pat),
    split = vim.fn.split("one,  two;  three", [[[,;]\s\+]]),
    sub = vim.fn.substitute("foo1 foo2 foo3", [[foo\d]], "X", "g"),
    eq = vim.fn.eval([['hello_123' =~# '^hello_\d\+$']]),
  }

  -- 4. Recursive substitute() on the SAME pattern (tests Prog::in_use reentrancy!)
  res.recursive_sub = vim.fn.eval(
    [[substitute('foo bar foo', 'foo', '\=substitute(submatch(0), "foo", "BAZ", "")', 'g')]]
  )

  -- 5. &cpoptions 'l' flag changes [...] backslash interpretation
  local orig_cpo = vim.o.cpoptions
  vim.cmd("set cpo-=l")
  local cpo_no_l = vim.fn.match("a\\b", [[\[\|\([a\b]\)]])
  local cpo_no_l_bs = vim.fn.eval([['\' =~ '[\t\\]']])
  vim.cmd("set cpo+=l")
  local cpo_with_l_bs = vim.fn.eval([['\' =~ '[\t\\]']])
  vim.o.cpoptions = orig_cpo
  res.cpo_lit = { no_l = cpo_no_l, no_l_bs = cpo_no_l_bs, with_l_bs = cpo_with_l_bs }

  -- 6. &regexpengine 1 vs 2
  vim.o.regexpengine = 1
  local re1 = vim.fn.matchstr("abc123def", [[\d\+]])
  vim.o.regexpengine = 2
  local re2 = vim.fn.matchstr("abc123def", [[\d\+]])
  vim.o.regexpengine = 0
  res.re_engines = { re1 = re1, re2 = re2 }

  -- 7. Multiline had_eol restoration on repeated :%s/\n/ /g
  vim.cmd("enew!")
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "a", "b", "c" })
  vim.cmd([[%s/\n/ /g]])
  local join1 = vim.api.nvim_buf_get_lines(0, 0, -1, false)
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "x", "y", "z" })
  vim.cmd([[%s/\n/ /g]])
  local join2 = vim.api.nvim_buf_get_lines(0, 0, -1, false)
  res.had_eol = { join1 = join1, join2 = join2 }

  -- 8. 'formatlistpat' (RS-198)
  vim.cmd("enew!")
  vim.bo.textwidth = 30
  vim.bo.formatoptions = "tqn"
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {
    "1. first item with enough words to wrap nicely across two lines",
    "2. second item with enough words to wrap nicely across two lines",
  })
  vim.cmd("normal! gggqG")
  res.formatlistpat = vim.api.nvim_buf_get_lines(0, 0, -1, false)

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

    with tempfile.TemporaryDirectory(prefix="rs166-parity-") as td_str:
        td = Path(td_str).resolve()
        parity_lua = td / "parity.lua"
        parity_lua.write_text(PARITY_LUA, encoding="utf-8")

        rvi_env = lua_env()
        rvi_env["VIMRUNTIME"] = str(ROOT / "runtime")
        stats_path = td / "regcomp_count.txt"
        rvi_env["RVI_REGCOMP_STATS_PATH"] = str(stats_path)

        rvi_res = run_lua(rvi_bin, rvi_env, parity_lua, td / "rvi.json")
        assert rvi_res["recursive_sub"] == "BAZ bar BAZ", f"recursive_sub failed: {rvi_res['recursive_sub']}"
        assert rvi_res["builtins"]["matchstr"] == "target_word", f"matchstr failed: {rvi_res['builtins']}"
        assert rvi_res["had_eol"]["join1"] == ["a b c "], f"had_eol join1 failed: {rvi_res['had_eol']}"
        assert rvi_res["had_eol"]["join2"] == ["x y z "], f"had_eol join2 failed: {rvi_res['had_eol']}"

        assert stats_path.exists(), "RVI_REGCOMP_STATS_PATH was not written"
        compiles = int(stats_path.read_text(encoding="utf-8").strip())
        # 100x searchpair + 100x search + 100x matchstr + hlsearch/builtins (+ ~110 startup patterns):
        # without Prog cache this compiles ~962 times; with shared Prog cache it compiles ~127 times.
        assert compiles <= 200, (
            f"RS-166: expected <= 200 regex compiles across startup + repeated search/builtins/hlsearch, got {compiles}"
        )

        if nvim_bin:
            nvim_res = run_lua(nvim_bin, editor_env(nvim_bin), parity_lua, td / "nvim.json")
            if rvi_res != nvim_res:
                print("RS-166 PARITY MISMATCH:\nrvi:", rvi_res, "\nnvim:", nvim_res, file=sys.stderr)
                return 1

    print(f"PASS: regex_rs166_cache_parity_regression (compiles={compiles})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
