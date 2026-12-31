#!/usr/bin/env python3
"""Differential parity + width-scan counter regression for RS-252 (popup menu width cache).

Verifies:
1. Navigating a 1,500-item popup menu (`<C-n>` x20, `<C-p>` x5) with ASCII + UTF-8
   candidates (`word`, `kind`, `menu`) produces identical `pum_getpos()` geometry
   (width, height, row, col, size, scrollbar) and selected text as official Neovim.
2. `compute_size` does <= 100 `reovim_text_screen_size` calls across the whole
   session (on main, it runs ~90,000+ calls — 3 per item on every key).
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

  vim.o.completeopt = "menu,menuone,noselect"
  vim.cmd("enew!")
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "" })

  local items = {}
  for i = 1, 1500 do
    if i == 1 then
      items[i] = { word = "alpha_wide_\xed\x95\x9c\xea\xb8\x80", kind = "Func", menu = "[LSP]" }
    elseif i == 2 then
      items[i] = { word = "alpha_caf\xc3\xa9_item", kind = "Var", menu = "[buf]" }
    else
      items[i] = {
        word = string.format("alpha_candidate_%04d", i),
        kind = (i % 2 == 0) and "Function" or "Variable",
        menu = "[source]",
      }
    end
  end

  _G.RS252_OPEN = function()
    vim.fn.complete(1, items)
    return ""
  end
  _G.RS252_SNAP = function()
    res.pos_open = vim.fn.pum_getpos()
    res.pumvisible = vim.fn.pumvisible()
    res.line = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]
    return ""
  end

  vim.api.nvim_set_keymap("i", "<F5>", "<C-R>=v:lua.RS252_OPEN()<CR>", { noremap = true, silent = true })
  vim.api.nvim_set_keymap("i", "<F6>", "<C-R>=v:lua.RS252_SNAP()<CR>", { noremap = true, silent = true })

  -- Open popup, step through 20 candidates + back 5, snapshot while open, then accept
  local keys = vim.api.nvim_replace_termcodes(
    "i<F5>" .. string.rep("<C-n>", 20) .. string.rep("<C-p>", 5) .. "<F6><C-y><Esc>",
    true, false, true
  )
  vim.api.nvim_feedkeys(keys, "tx", false)
  res.final_line = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]

  vim.fn.writefile({ vim.json.encode(res) }, out_path)
end, debug.traceback)
if not ok then
  io.stderr:write("PARITY ERROR: " .. tostring(err) .. "\n")
  vim.cmd("cq!")
end
vim.cmd("qa!")
'''

DISPLAY_WIDTH_MATRIX_LUA = r'''
local ok, err = xpcall(function()
  local out_path = vim.env.OUT_JSON
  local res = {}

  vim.o.columns = 80
  vim.o.lines = 24
  vim.o.completeopt = "menu,menuone"

  local function run_pum_case(name, items, init_fn, mutate_fn)
    vim.cmd("enew!")
    vim.api.nvim_buf_set_lines(0, 0, -1, false, { "" })
    vim.o.display = ""
    vim.o.isprint = "@,161-255"
    vim.o.ambiwidth = "single"
    vim.o.emoji = true
    vim.fn.setcellwidths({})
    if init_fn then
      init_fn()
    end

    local step = 0
    local case_res = {}
    local aug = vim.api.nvim_create_augroup("DisplayWidthMatrix_" .. name, { clear = true })
    vim.api.nvim_create_autocmd("CompleteChanged", {
      group = aug,
      callback = function()
        step = step + 1
        if step == 1 then
          case_res.before = vim.fn.pum_getpos()
          mutate_fn()
        elseif step == 2 then
          case_res.after = vim.fn.pum_getpos()
        end
      end,
    })

    _G._DWM_OPEN = function()
      vim.fn.complete(1, items)
      return ""
    end

    local keys = vim.api.nvim_replace_termcodes(
      "i<C-r>=v:lua._DWM_OPEN()<CR><C-n><C-n><Esc>",
      true, false, true
    )
    vim.api.nvim_feedkeys(keys, "tx", false)
    vim.api.nvim_del_augroup_by_id(aug)
    res[name] = case_res
  end

  -- 1. display=uhex (#7/50 repro): '\x01' changes width 2 (^A) -> 4 (<01>)
  run_pum_case(
    "pum_uhex",
    { "aaaaaaaaaaaaaaa\001b", "short", "third" },
    nil,
    function() vim.o.display = "uhex" end
  )

  -- 2. isprint in-place g_chartab mutation: U+0080 printable (1) -> unprintable (4, <80>)
  run_pum_case(
    "pum_isprint",
    { "aaaaaaaaaaaaaaa\xc2\x80b", "short", "third" },
    function() vim.o.isprint = "@,128-255" end,
    function() vim.o.isprint = "@,161-255" end
  )

  -- 3. setcellwidths same-size replacement (tests allocator pointer reuse)
  run_pum_case(
    "pum_setcellwidths",
    { "aaaaaaaaaaaaaaa\xe2\x96\xb6b", "short", "third" },
    function() vim.fn.setcellwidths({ { 0x25b6, 0x25b6, 1 } }) end,
    function() vim.fn.setcellwidths({ { 0x25b6, 0x25b6, 2 } }) end
  )

  -- 4. ambiwidth single -> double on U+25CB (○)
  run_pum_case(
    "pum_ambiwidth",
    { "aaaaaaaaaaaaaaa\xe2\x97\x8bb", "short", "third" },
    function() vim.o.ambiwidth = "single" end,
    function() vim.o.ambiwidth = "double" end
  )

  -- 5. emoji false -> true on U+1F574 (🕴, neutral East_Asian_Width emoji: 1 -> 2)
  run_pum_case(
    "pum_emoji",
    { "aaaaaaaaaaaaaaa\xf0\x9f\x95\xb4b", "short", "third" },
    function() vim.o.emoji = false end,
    function() vim.o.emoji = true end
  )

  -- 6. breakindent warm-cache invalidation across display-width mutations
  vim.cmd("enew!")
  vim.o.display = ""
  vim.o.isprint = "@,161-255"
  vim.o.ambiwidth = "single"
  vim.o.emoji = false
  vim.fn.setcellwidths({})
  vim.wo.wrap = true
  vim.wo.breakindent = true
  vim.wo.breakindentopt = "list:-1"
  vim.bo.formatlistpat = [[^\s*\%(\S\+\s\+\)]]
  vim.api.nvim_win_set_width(0, 20)
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {
    "\xe2\x97\x8b\xf0\x9f\x95\xb4\xe2\x96\xb6 " .. string.rep("x", 30),
  })
  vim.cmd("redraw!")
  local bri = {}
  bri.initial = vim.fn.screenpos(0, 1, 25)
  vim.o.ambiwidth = "double"
  vim.cmd("redraw!")
  bri.after_ambiwidth = vim.fn.screenpos(0, 1, 25)
  vim.o.emoji = true
  vim.cmd("redraw!")
  bri.after_emoji = vim.fn.screenpos(0, 1, 25)
  vim.fn.setcellwidths({ { 0x25b6, 0x25b6, 2 } })
  vim.cmd("redraw!")
  bri.after_cellwidths = vim.fn.screenpos(0, 1, 25)
  vim.fn.setcellwidths({})
  res.breakindent = bri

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
    ap.add_argument("pos_bin", nargs="?")
    ap.add_argument("--bin", dest="opt_bin")
    args = ap.parse_args()
    bin_arg = args.opt_bin or args.pos_bin
    if not bin_arg:
        ap.error("binary path required")

    rvi_bin = str(Path(bin_arg).resolve())
    nvim_bin = oracle_path()

    with tempfile.TemporaryDirectory(prefix="rs252-parity-") as td_str:
        td = Path(td_str).resolve()
        parity_lua = td / "parity.lua"
        parity_lua.write_text(PARITY_LUA, encoding="utf-8")

        rvi_env = lua_env()
        rvi_env["VIMRUNTIME"] = str(ROOT / "runtime")
        stats_path = td / "pum_stats.json"
        rvi_env["RVI_PUM_WIDTH_STATS_PATH"] = str(stats_path)

        rvi_res = run_lua(rvi_bin, rvi_env, parity_lua, td / "rvi.json")
        assert rvi_res["pumvisible"] == 1, f"pumvisible: {rvi_res['pumvisible']}"
        assert rvi_res["pos_open"]["size"] == 1500, f"size: {rvi_res['pos_open']}"

        assert stats_path.exists(), "RVI_PUM_WIDTH_STATS_PATH was not written"
        scans = json.loads(stats_path.read_text(encoding="utf-8"))["width_scans"]
        if scans > 100:
            print(
                f"RS-252 FAIL: pum compute_size called screen-width scan {scans} times (expected <= 100)",
                file=sys.stderr,
            )
            return 1

        if nvim_bin:
            nvim_res = run_lua(nvim_bin, editor_env(nvim_bin), parity_lua, td / "nvim.json")
            if rvi_res != nvim_res:
                print("RS-252 PARITY MISMATCH:\nrvi:", rvi_res, "\nnvim:", nvim_res, file=sys.stderr)
                return 1

        matrix_lua = td / "matrix.lua"
        matrix_lua.write_text(DISPLAY_WIDTH_MATRIX_LUA, encoding="utf-8")
        rvi_matrix = run_lua(rvi_bin, rvi_env, matrix_lua, td / "rvi_matrix.json")
        # Self-check that every PUM mutation actually moved width (no vacuous cache test).
        for case_name in ("pum_uhex", "pum_isprint", "pum_setcellwidths", "pum_ambiwidth", "pum_emoji"):
            before_w = rvi_matrix[case_name]["before"]["width"]
            after_w = rvi_matrix[case_name]["after"]["width"]
            if after_w <= before_w:
                print(
                    f"RS-252 MATRIX FAIL ({case_name}): width did not increase: {before_w} -> {after_w}",
                    file=sys.stderr,
                )
                return 1
        if nvim_bin:
            nvim_matrix = run_lua(nvim_bin, editor_env(nvim_bin), matrix_lua, td / "nvim_matrix.json")
            if rvi_matrix != nvim_matrix:
                print(
                    "RS-252 DISPLAY WIDTH MATRIX MISMATCH:\nrvi:",
                    rvi_matrix,
                    "\nnvim:",
                    nvim_matrix,
                    file=sys.stderr,
                )
                return 1

    print(
        f"PASS: pum_rs252_width_cache_parity_regression (RS-252, width_scans={scans}, matrix=6/6)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
