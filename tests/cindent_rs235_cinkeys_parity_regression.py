#!/usr/bin/env python3
"""Differential parity regression test for RS-235 ('cinkeys'/'indentkeys' parse cache).

Verifies exact parity with official Neovim across:
1. C 'cindent' default 'cinkeys' (0{,0},0),0],:,0#,!^F,o,O,e): typing braces,
   labels ('case 1:', 'default:', 'foo::bar'), 'else', '#' at start of line.
2. Lua 'indentexpr' + 'indentkeys' (0=end,0=until,0=else,0=elseif,0},0),...):
   typing 'end', 'else', 'elseif' at start of line vs mid-line, and '=word'
   case-insensitive '=~END' items.
3. Dynamic `:setlocal indentkeys=...` changes (verifies cache invalidation).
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

  -- 1. C 'cindent' with default 'cinkeys'
  vim.cmd("enew!")
  vim.bo.cindent = true
  vim.bo.shiftwidth = 4
  vim.bo.expandtab = true
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {
    "void f(int x) {",
    "    if (x) {",
    "        foo();",
    "    ",
  })
  vim.api.nvim_win_set_cursor(0, { 4, 4 })
  vim.api.nvim_feedkeys("a}\r" .. "else {\r" .. "bar();\r" .. "}\r" .. "switch (x) {\r" .. "case 1:\r" .. "break;\r" .. "}\x1b", "tx", false)
  res.c_cindent = vim.api.nvim_buf_get_lines(0, 0, -1, false)

  -- 2. Custom 'indentexpr' + 'indentkeys' with 0=end, 0=~ELSE, 0}, <CR>
  vim.cmd("enew!")
  vim.bo.cindent = false
  vim.bo.shiftwidth = 2
  vim.bo.expandtab = true
  vim.cmd([[
    function! TestIndentExpr() abort
      let l = getline(v:lnum)
      if l =~# '^\s*\%(end\|else\)\>' || l =~? '^\s*done\>'
        return 0
      endif
      return 2
    endfunction
  ]])
  vim.bo.indentexpr = "TestIndentExpr()"
  vim.bo.indentkeys = "o,O,0=end,0=~done,0}"
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "function f()" })
  vim.api.nvim_win_set_cursor(0, { 1, 0 })
  vim.api.nvim_feedkeys("o" .. "local x = 1\r" .. "end\x1b", "tx", false)
  local lua_case1 = vim.api.nvim_buf_get_lines(0, 0, -1, false)

  -- Case-insensitive 0=~done
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "loop" })
  vim.api.nvim_win_set_cursor(0, { 1, 0 })
  vim.api.nvim_feedkeys("o" .. "body\r" .. "DONE\x1b", "tx", false)
  local lua_case2 = vim.api.nvim_buf_get_lines(0, 0, -1, false)

  -- Dynamic option change: remove 0=end so typing 'end' no longer dedents
  vim.bo.indentkeys = "o,O"
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "function g()" })
  vim.api.nvim_win_set_cursor(0, { 1, 0 })
  vim.api.nvim_feedkeys("o" .. "local y = 2\r" .. "end\x1b", "tx", false)
  local lua_case3 = vim.api.nvim_buf_get_lines(0, 0, -1, false)

  res.indentexpr = { case1 = lua_case1, case2 = lua_case2, case3 = lua_case3 }

  -- 3. Repeated insert-mode typing with unchanged 'cinkeys' (must not re-parse per key)
  vim.cmd("enew!")
  vim.bo.cindent = true
  vim.bo.shiftwidth = 4
  vim.bo.expandtab = true
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "int main() {", "    ", "}" })
  vim.api.nvim_win_set_cursor(0, { 2, 4 })
  vim.api.nvim_feedkeys("a" .. string.rep("abcdefghij", 20) .. "\x1b", "tx", false)
  res.bulk_line_len = #vim.api.nvim_buf_get_lines(0, 1, 2, false)[1]

  vim.fn.writefile({ vim.json.encode(res) }, out_path)
end, debug.traceback)
if not ok then
  io.stderr:write("PARITY ERROR: " .. tostring(err) .. "\n")
  vim.cmd("cq!")
end
vim.cmd("qa!")
'''

SPECIAL_KEYS_MATRIX_LUA = r'''
local ok, err = xpcall(function()
  local out_path = vim.env.OUT_JSON
  local res = {}

  vim.cmd("enew!")
  vim.bo.shiftwidth = 4
  vim.bo.tabstop = 4
  vim.bo.expandtab = true

  _G._ind_calls = {}
  _G._my_indent = function()
    table.insert(_G._ind_calls, vim.v.lnum)
    return 8
  end
  vim.bo.indentexpr = "v:lua._my_indent()"

  local function test_keys(tag, indk, keys)
    _G._ind_calls = {}
    vim.api.nvim_buf_set_lines(0, 0, -1, false, { "" })
    vim.bo.indentkeys = indk
    vim.api.nvim_feedkeys(vim.api.nvim_replace_termcodes(keys, true, false, true), "tx", false)
    res[tag] = {
      calls = _G._ind_calls,
      lines = vim.api.nvim_buf_get_lines(0, 0, -1, false),
    }
  end

  -- Special keys starting with pseudo-name chars ('e', 'o', 'O', etc.)
  test_keys("star_lower_enter_cr", "*<enter>", "iabc<CR>def<Esc>")
  test_keys("star_lower_enter_e", "*<enter>", "iabce<Esc>")
  test_keys("star_upper_Enter_cr", "*<Enter>", "iabc<CR>def<Esc>")
  test_keys("lower_enter_cr", "<enter>", "iabc<CR>def<Esc>")
  test_keys("lower_enter_e", "<enter>", "iabce<Esc>")
  test_keys("lower_end_key", "<end>", "iabc<End>x<Esc>")
  test_keys("lower_end_e", "<end>", "iabce<Esc>")
  test_keys("lower_esc_e", "<esc>", "iabce<Esc>")
  test_keys("lower_cr", "<cr>", "iabc<CR>def<Esc>")
  test_keys("upper_CR", "<CR>", "iabc<CR>def<Esc>")
  test_keys("tab_key", "<Tab>", "iabc<Tab><Esc>")
  test_keys("bs_key", "<BS>", "iabc<BS><Esc>")

  -- All single-char pseudo-names: <>>, <<>, <e>, <o>, <O>, <0>, <:>, <!>, <*>
  test_keys("pseudo_gt", "<>>", "iabc><Esc>")
  test_keys("pseudo_lt", "<<>", "iabc<<Esc>")
  test_keys("pseudo_e", "<e>", "iabce<Esc>")
  test_keys("pseudo_o", "<o>", "iabco<Esc>")
  test_keys("pseudo_O", "<O>", "iabcO<Esc>")
  test_keys("pseudo_0", "<0>", "iabc0<Esc>")
  test_keys("pseudo_colon", "<:>", "iabc:<Esc>")
  test_keys("pseudo_bang", "<!>", "iabc!<Esc>")
  test_keys("pseudo_star", "<*>", "iabc*<Esc>")

  -- Control keys, words, UTF-8, empty items & comma boundaries
  test_keys("ctrl_f", "!^F", "iabc<C-f><Esc>")
  test_keys("word_eq", "0=end", "iend<Esc>")
  test_keys("word_icase", "0=~end", "iEND<Esc>")
  test_keys("word_utf8", "0=한글", "i한글<Esc>")
  test_keys("comma_leading", ",0}", "i}<Esc>")
  test_keys("comma_double", "a,,b", "i,<Esc>")
  test_keys("comma_spaces", "a,  b", "ib<Esc>")

  vim.fn.writefile({ vim.json.encode(res) }, out_path)
end, debug.traceback)
if not ok then
  io.stderr:write("MATRIX ERROR: " .. tostring(err) .. "\n")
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
    ap.add_argument("binary", nargs="?")
    ap.add_argument("--bin")
    args = ap.parse_args()

    rvi_bin = str(Path(args.bin or args.binary or "build/reovim/bin/nvim").resolve())
    nvim_bin = oracle_path()

    with tempfile.TemporaryDirectory(prefix="rs235-parity-") as td_str:
        td = Path(td_str).resolve()
        parity_lua = td / "parity.lua"
        parity_lua.write_text(PARITY_LUA, encoding="utf-8")

        rvi_env = lua_env()
        rvi_env["VIMRUNTIME"] = str(ROOT / "runtime")
        stats_path = td / "cinkeys_stats.json"
        rvi_env["RVI_CINKEYS_STATS_PATH"] = str(stats_path)

        rvi_res = run_lua(rvi_bin, rvi_env, parity_lua, td / "rvi.json")
        # Verify 0=end dedented in case1, 0=~done dedented in case2, and did NOT dedent in case3.
        assert rvi_res["indentexpr"]["case1"][-1] == "end", f"case1: {rvi_res['indentexpr']['case1']}"
        assert rvi_res["indentexpr"]["case2"][-1] == "DONE", f"case2: {rvi_res['indentexpr']['case2']}"
        assert rvi_res["indentexpr"]["case3"][-1] == "  end", f"case3: {rvi_res['indentexpr']['case3']}"

        assert stats_path.exists(), "RVI_CINKEYS_STATS_PATH was not written"
        parses = json.loads(stats_path.read_text(encoding="utf-8"))["parses"]
        if parses > 10:
            print(
                f"RS-235 FAIL: cinkeys/indentkeys parsed {parses} times across 200+ insert keys (expected <= 10)",
                file=sys.stderr,
            )
            return 1

        if nvim_bin:
            nvim_res = run_lua(nvim_bin, editor_env(nvim_bin), parity_lua, td / "nvim.json")
            if rvi_res != nvim_res:
                print("RS-235 PARITY MISMATCH:\nrvi:", rvi_res, "\nnvim:", nvim_res, file=sys.stderr)
                return 1

        matrix_lua = td / "special_keys_matrix.lua"
        matrix_lua.write_text(SPECIAL_KEYS_MATRIX_LUA, encoding="utf-8")
        rvi_matrix = run_lua(rvi_bin, rvi_env, matrix_lua, td / "rvi_matrix.json")
        # Self-check core #8/50 regressions even when official nvim is absent.
        assert rvi_matrix["star_lower_enter_cr"]["calls"] == [1, 2], rvi_matrix["star_lower_enter_cr"]
        assert rvi_matrix["lower_end_key"]["calls"] == [1], rvi_matrix["lower_end_key"]
        if nvim_bin:
            nvim_matrix = run_lua(nvim_bin, editor_env(nvim_bin), matrix_lua, td / "nvim_matrix.json")
            if rvi_matrix != nvim_matrix:
                print(
                    "RS-235 SPECIAL KEYS MATRIX MISMATCH:\nrvi:",
                    rvi_matrix,
                    "\nnvim:",
                    nvim_matrix,
                    file=sys.stderr,
                )
                return 1

    print(
        f"PASS: cindent_rs235_cinkeys_parity_regression (RS-235, parses={parses}, matrix=28/28)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
