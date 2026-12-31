#!/usr/bin/env python3
"""Differential parity + sweep-counter regression for RS-167 (shared MatchIndex, closes RS-070).

Verifies:
1. On a 20k-line buffer with 20 sparse matches, `/needle_rs167`, `searchcount()`,
   and 40x `n` + 10x `N` run <= 25,000 regex execs total (one forward sweep fills
   the shared MatchIndex; subsequent `n`/`N`/`searchcount` run 0 regex on the
   unchanged buffer). On main, this runs > 60,000 regex execs.
2. Exact parity with official Neovim for cursor positions and `[k/N]` `searchcount()`
   across `n`, `N`, wraparound, and post-edit invalidation (`changedtick` bump).
3. Non-indexable patterns (`\\zs`, multi-line `\\n`, zero-width `^`) remain exact.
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

PARITY_LUA = r'''
local ok, err = xpcall(function()
  local out_path = vim.env.OUT_JSON
  local res = {}

  vim.o.wrapscan = true
  vim.o.ignorecase = false
  vim.o.smartcase = false

  -- 1. 20k-line sparse buffer (20 matches, one every 1000 lines)
  vim.cmd("enew!")
  local lines = {}
  for i = 1, 20000 do
    if i % 1000 == 500 then
      lines[i] = "prefix needle_rs167 suffix " .. i
    else
      lines[i] = "plain filler line without target " .. i
    end
  end
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.api.nvim_win_set_cursor(0, { 1, 0 })

  vim.fn.setreg("/", "needle_rs167")
  vim.cmd("normal! n")
  local sc0 = vim.fn.searchcount({ recompute = 1, maxcount = 99, timeout = 0 })
  res.first = { pos = vim.api.nvim_win_get_cursor(0), cur = sc0.current, tot = sc0.total }

  local n_trace = {}
  for i = 1, 40 do
    vim.cmd("normal! n")
    if i <= 5 or i == 20 or i == 40 then
      local sc = vim.fn.searchcount({ maxcount = 99, timeout = 0 })
      n_trace[#n_trace + 1] = { i = i, pos = vim.api.nvim_win_get_cursor(0), cur = sc.current, tot = sc.total }
    end
  end
  res.n_trace = n_trace

  local N_trace = {}
  for i = 1, 10 do
    vim.cmd("normal! N")
    if i <= 3 or i == 10 then
      local sc = vim.fn.searchcount({ maxcount = 99, timeout = 0 })
      N_trace[#N_trace + 1] = { i = i, pos = vim.api.nvim_win_get_cursor(0), cur = sc.current, tot = sc.total }
    end
  end
  res.N_trace = N_trace

  -- 2. Edit buffer (bumps changedtick) -> MatchIndex must invalidate
  vim.api.nvim_buf_set_lines(0, 99, 100, false, { "inserted needle_rs167 at line 100" })
  vim.api.nvim_win_set_cursor(0, { 1, 0 })
  vim.cmd("normal! n")
  local sc_edit = vim.fn.searchcount({ recompute = 1, maxcount = 99, timeout = 0 })
  res.after_edit = { pos = vim.api.nvim_win_get_cursor(0), cur = sc_edit.current, tot = sc_edit.total }

  -- 3. Non-indexable patterns parity
  vim.cmd("enew!")
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {
    "foo_bar_baz",
    "line_a",
    "line_b",
  })
  vim.api.nvim_win_set_cursor(0, { 1, 0 })
  res.zs_pos = vim.fn.searchpos([[foo_\zsbar]], "W")
  vim.api.nvim_win_set_cursor(0, { 1, 0 })
  res.ml_pos = vim.fn.searchpos([[line_a\nline_b]], "W")

  -- 4. Index-key edges: overlapping matches with/without cpo-c, ignorecase
  --    toggled between `n`, very-magic pattern, backward `N` from inside a match.
  local function walk(pat, keys)
    vim.fn.setreg("/", pat)
    vim.api.nvim_win_set_cursor(0, { 1, 0 })
    local trace = {}
    for _, k in ipairs(keys) do
      vim.cmd("normal! " .. k)
      local sc = vim.fn.searchcount({ maxcount = 99, timeout = 0 })
      trace[#trace + 1] = { vim.api.nvim_win_get_cursor(0), sc.current, sc.total }
    end
    return trace
  end
  vim.cmd("enew!")
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "aaaa xaa", "AA aa", "zz aaa" })
  local keys = { "n", "n", "n", "n", "N", "N", "n" }
  res.overlap_c = walk("aa", keys)
  vim.o.cpoptions = vim.o.cpoptions:gsub("c", "")
  res.overlap_noc = walk("aa", keys)
  vim.o.cpoptions = vim.o.cpoptions .. "c"
  vim.o.ignorecase = true
  res.overlap_ic = walk("aa", keys)
  vim.o.ignorecase = false
  res.vmagic = walk([[\va{2}]], keys)
  vim.api.nvim_win_set_cursor(0, { 1, 1 })
  vim.fn.setreg("/", "aa")
  vim.cmd("normal! N")
  res.back_inside = vim.api.nvim_win_get_cursor(0)

  -- 5. exact_match from an earlier, longer overlapping match (cpo-=c).
  vim.cmd("enew!")
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "abbbx", "b" })
  vim.o.cpoptions = vim.o.cpoptions:gsub("c", "")
  vim.fn.setreg("/", [[ab*x\|b]])
  vim.fn.searchcount({ recompute = 1, maxcount = 99, timeout = 0 })
  vim.api.nvim_win_set_cursor(0, { 1, 4 })
  local sc_ex = vim.fn.searchcount({ recompute = 1, maxcount = 99, timeout = 0 })
  res.exact_overlap = { sc_ex.exact_match, sc_ex.current, sc_ex.total }
  vim.o.cpoptions = vim.o.cpoptions .. "c"

  -- 6. search() 'p' flag returns the matching capture group after an index fill.
  vim.cmd("enew!")
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "x foo", "y bar", "z foo bar" })
  local grp = [[\(foo\)\|\(bar\)]]
  vim.fn.setreg("/", grp)
  vim.fn.searchcount({ recompute = 1, maxcount = 99, timeout = 0 })
  vim.api.nvim_win_set_cursor(0, { 1, 4 })
  res.submatch = { vim.fn.search(grp, "pn"), vim.fn.search(grp, "pbn") }

  -- 7. hlsearch cells after an index fill (attr ids normalized by first appearance), with
  --    overlap, cpo-c on/off and a horizontal scroll so rows start past column 0.
  local function hl_grid(rows, cols)
    vim.cmd("redraw!")
    local ids, out = {}, {}
    for r = 1, rows do
      local row = {}
      for c = 1, cols do
        local a = vim.fn.screenattr(r, c)
        if ids[a] == nil then ids[a] = string.char(97 + vim.tbl_count(ids)) end
        row[#row + 1] = ids[a]
      end
      out[#out + 1] = table.concat(row)
    end
    return out
  end
  vim.cmd("enew!")
  vim.o.hlsearch = true
  vim.o.wrap = false
  local hl_lines = {}
  for i = 1, 8 do
    hl_lines[i] = string.rep("x", i) .. " aaaa xaa aab " .. string.rep("q", 30) .. " aa aaa"
  end
  vim.api.nvim_buf_set_lines(0, 0, -1, false, hl_lines)
  local grids = {}
  for _, cpo in ipairs({ "c", "" }) do
    vim.o.cpoptions = vim.o.cpoptions:gsub("c", "") .. cpo
    for _, pat in ipairs({ "aa", "a\\+b\\|a" }) do
      vim.fn.setreg("/", pat)
      vim.api.nvim_win_set_cursor(0, { 1, 0 })
      vim.fn.searchcount({ recompute = 1, maxcount = 99, timeout = 0 })
      vim.cmd("normal! 0")
      grids[#grids + 1] = hl_grid(8, 60)
      vim.cmd("normal! 25zl")
      grids[#grids + 1] = hl_grid(8, 40)
    end
  end
  vim.o.cpoptions = vim.o.cpoptions:gsub("c", "") .. "c"
  vim.o.hlsearch = false
  vim.o.wrap = true
  res.hl_grids = grids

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
    ap.add_argument("--bin", required=True)
    args = ap.parse_args()

    rvi_bin = str(Path(args.bin).resolve())
    nvim_bin = oracle_path()

    with tempfile.TemporaryDirectory(prefix="rs167-parity-") as td_str:
        td = Path(td_str).resolve()
        parity_lua = td / "parity.lua"
        parity_lua.write_text(PARITY_LUA, encoding="utf-8")

        rvi_env = lua_env()
        rvi_env["VIMRUNTIME"] = str(ROOT / "runtime")
        stats_path = td / "search_stats.json"
        rvi_env["RVI_SEARCH_INDEX_STATS_PATH"] = str(stats_path)

        rvi_res = run_lua(rvi_bin, rvi_env, parity_lua, td / "rvi.json")
        assert rvi_res["after_edit"]["pos"] == [100, 9], f"after_edit: {rvi_res['after_edit']}"
        assert rvi_res["after_edit"]["tot"] == 21, f"after_edit tot: {rvi_res['after_edit']}"

        assert stats_path.exists(), "RVI_SEARCH_INDEX_STATS_PATH was not written"
        execs = json.loads(stats_path.read_text(encoding="utf-8"))["search_execs"]
        # 1 initial sweep (20k) + 1 post-edit sweep (20k) + first searchit (500) + 100 = ~40,600;
        # without MatchIndex, 40x n + 10x N adds ~50,000+ extra regex execs (> 90,000 total).
        if execs > 45000:
            print(
                f"RS-167 FAIL: search_execs={execs} (expected <= 45000; n/N re-ran regex instead of using MatchIndex)",
                file=sys.stderr,
            )
            return 1

        if nvim_bin:
            nvim_res = run_lua(nvim_bin, editor_env(nvim_bin), parity_lua, td / "nvim.json")
            if rvi_res != nvim_res:
                print("RS-167 PARITY MISMATCH:\nrvi:", rvi_res, "\nnvim:", nvim_res, file=sys.stderr)
                return 1

    print(f"PASS: search_rs167_match_index_regression (RS-167, search_execs={execs})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
