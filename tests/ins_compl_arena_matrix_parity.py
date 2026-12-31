#!/usr/bin/env python3
"""Differential nvim 0.12.6 parity regression matrix for insert-mode completion arena ownership.

Covers:
1. Typing narrowing (`Aal<C-n>p<Esc>`) with `menuone,noselect` (P0 SIGABRT repro)
2. Narrowing + `<BS>` widening
3. `<C-e>` cancel and `<C-y>` accept
4. `<C-n>` / `<C-p>` cycling wrap-around
5. `completeopt` variants: menuone/noselect, noinsert, fuzzy, longest, popup
6. `complete()` dict items with abbr/kind/menu/info + `user_data` (string/number/dict)
7. Filter to 0 matches and recover with `<BS>`
8. Multiple consecutive re-completion cycles (arena clear & reuse)
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

MATRIX_LUA = r'''
local ok, err = xpcall(function()
  local kc = vim.keycode
  local results = {}

  local function setup_words(opt)
    vim.cmd("enew!")
    vim.bo.complete = "."
    vim.o.completeopt = opt
    vim.api.nvim_buf_set_lines(0, 0, -1, false, {
      "alpha alphabet alpine albatross beta",
      "",
    })
    vim.cmd("normal! G")
  end

  local function run_keys(opt, keys)
    setup_words(opt)
    vim.api.nvim_feedkeys(kc(keys), "xt", false)
    return vim.api.nvim_get_current_line()
  end

  -- 1. P0 repro: typing narrowing with menuone,noselect
  results.narrow_noselect = run_keys("menuone,noselect", "Aal<C-n>p<Esc>")
  results.narrow_noselect_accept = run_keys("menuone,noselect", "Aal<C-n>ph<C-n><C-y><Esc>")

  -- 2. Narrowing + <BS> widening
  results.narrow_bs = run_keys("menuone,noselect", "Aal<C-n>ph<BS>p<C-n><C-y><Esc>")

  -- 3. <C-e> cancel & <C-y> accept
  results.ctrl_e_cancel = run_keys("menuone,noselect", "Aal<C-n>p<C-n><C-e><Esc>")
  results.ctrl_y_accept = run_keys("menuone,noinsert", "Aal<C-n><C-n><C-y><Esc>")

  -- 4. <C-n>/<C-p> cycling wrap-around
  results.cycle_np = run_keys("menuone,noselect", "Aal<C-n><C-n><C-n><C-p><C-y><Esc>")

  -- 5. completeopt variants: fuzzy, longest, popup
  results.opt_fuzzy = run_keys("menuone,noselect,fuzzy", "Aap<C-n>h<C-n><C-y><Esc>")
  results.opt_longest = run_keys("menuone,noselect,longest", "Aal<C-n>p<BS><Esc>")
  results.opt_popup = run_keys("menuone,noselect,popup", "Aal<C-n>p<C-n><C-y><Esc>")

  -- 6. Dict complete() with display fields + user_data (string, number, table) + narrow + <BS> + <C-y>
  local captured_user_data = nil
  _G._dict_comp = function()
    vim.fn.complete(1, {
      { word = "alpha_fn", abbr = "alpha_fn()", kind = "f", menu = "[LSP]", info = "Alpha doc", user_data = "u_str" },
      { word = "alpine_fn", abbr = "alpine_fn()", kind = "f", menu = "[LSP]", info = "Alpine doc", user_data = 42 },
      { word = "albatross_fn", abbr = "albatross_fn()", kind = "m", menu = "[LSP]", info = "Bird doc", user_data = { id = 7 } },
    })
    return ""
  end
  _G._cap_completed = function()
    local info = vim.fn.complete_info({ "items", "selected" })
    captured_user_data = { count = #(info.items or {}), selected = info.selected }
    return ""
  end
  vim.cmd("enew!")
  vim.o.completeopt = "menuone,noselect"
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "" })
  vim.api.nvim_feedkeys(kc("i<C-r>=v:lua._dict_comp()<CR>alp<BS>pi<C-n><C-r>=v:lua._cap_completed()<CR><C-y><Esc>"), "xt", false)
  results.dict_narrow_line = vim.api.nvim_get_current_line()
  results.dict_narrow_info = captured_user_data

  -- 7. Filter to 0 matches, and recover via <BS>
  results.zero_matches = run_keys("menuone,noselect", "Aal<C-n>zzz<Esc>")
  results.zero_matches_recover = run_keys("menuone,noselect", "Aal<C-n>zzz<BS><BS><BS>pi<C-n><C-y><Esc>")

  -- 8. Consecutive re-completions (arena clear & reuse)
  local recompl = {}
  for i = 1, 5 do
    recompl[i] = run_keys("menuone,noselect", "Aal<C-n>p<BS>p<C-n><C-y><Esc>")
  end
  results.recompletion = recompl

  print("MATRIX_PROBE=" .. vim.json.encode(results))
end, debug.traceback)
if not ok then
  io.stderr:write("MATRIX ERROR: " .. tostring(err) .. "\n")
  vim.cmd("cq!")
end
vim.cmd("qa!")
'''


def run_probe(binary: Path, runtime: Path | None) -> dict:
    env = editor_env(binary)
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    p = subprocess.run(
        [str(binary), "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-n", "-c", f"lua {MATRIX_LUA}"],
        env=env,
        capture_output=True,
        text=True,
        timeout=30,
    )
    assert p.returncode == 0, f"{binary} failed rc={p.returncode}\nstderr={p.stderr}\nstdout={p.stdout}"
    for line in (p.stdout + "\n" + p.stderr).splitlines():
        if "MATRIX_PROBE=" in line:
            return json.loads(line.split("MATRIX_PROBE=", 1)[1])
    raise AssertionError(f"missing MATRIX_PROBE= in output:\nstdout={p.stdout}\nstderr={p.stderr}")


def main() -> int:
    rvi = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi"
    runtime = ROOT / "runtime"
    want = run_probe(ORACLE, None)
    got = run_probe(rvi, runtime)
    assert got == want, f"ins_compl_arena_matrix_parity mismatch:\ngot ={got}\nwant={want}"
    print(f"PASS ins_compl_arena_matrix_parity ({len(got)} cases exact match with nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
