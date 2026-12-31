#!/usr/bin/env python3
"""Regression parity test for statusline/statuscolumn temporary-buffer NUL termination (P0 #14 / R291).

Verifies `nvim_eval_statusline()` (`str`, `width`, and `highlights`) parity against Neovim when
`%C` (foldcolumn) and `%s` / `%l` share the stack `temporary[70]` scratch buffer with prior
items (`%s`, `%P`, `%y`, `%Y`, `%{...}`, `%a`, UTF-8 `fillchars`, width modifiers).

Usage:
  python3 tests/statusline_nul_termination_parity.py [path/to/rvi]
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path
from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_RVI = ROOT / "target/release/rvi"

LUA_SCRIPT = r"""
local out_path = ...

local function eval_case(fmt, opts)
  local res = vim.api.nvim_eval_statusline(fmt, opts)
  local hls = {}
  if res.highlights then
    for _, h in ipairs(res.highlights) do
      hls[#hls + 1] = { start = h.start, group = h.group }
    end
  end
  return { str = res.str, width = res.width, highlights = hls }
end

vim.wo.foldenable = true
vim.wo.foldmethod = 'manual'
vim.wo.number = true
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'a', 'b', 'c', 'd', 'e' })
vim.cmd('2,4fold')
vim.cmd('2foldopen')
vim.bo.filetype = 'javascript'
vim.fn.sign_define('S1', { text = 'AB', texthl = 'Error' })
vim.fn.sign_define('S2', { text = 'CD', texthl = 'Search' })
vim.fn.sign_place(1, 'g', 'S1', vim.api.nvim_get_current_buf(), { lnum = 2, priority = 10 })
vim.fn.sign_place(2, 'g', 'S2', vim.api.nvim_get_current_buf(), { lnum = 2, priority = 20 })

local results = {}

-- 1. Exact P0 #14 repro: %s (4 bytes) followed by %C (2 bytes)
vim.wo.signcolumn = 'yes:2'
vim.wo.foldcolumn = '2'
results.repro_sign2_fold2 = eval_case('%s|%C|', { use_statuscol_lnum = 2, highlights = true })

-- 2. Canonical statuscolumn %s%C%l across unfolded/fold-start/interior/end lines
for lnum = 1, 5 do
  results['statuscol_s_C_l_' .. lnum] = eval_case('%s%C%l', { use_statuscol_lnum = lnum, highlights = true })
end

-- 3. Closed fold line with %s|%C|
vim.cmd('2foldclose')
results.repro_closed_fold = eval_case('%s|%C|', { use_statuscol_lnum = 2, highlights = true })
vim.cmd('2foldopen')

-- 4. Other temporary-buffer writers preceding shorter %C
vim.wo.foldcolumn = '1'
results.after_rel_pos_P = eval_case('%P|%C|', { use_statuscol_lnum = 2, highlights = true })
results.after_filetype_y = eval_case('%y|%C|', { use_statuscol_lnum = 2, highlights = true })
results.after_filetype_Y = eval_case('%Y|%C|', { use_statuscol_lnum = 2, highlights = true })
results.after_expr_curwin = eval_case('%{1}|%C|', { use_statuscol_lnum = 2, highlights = true })

-- 5. %a (arglist) preceding shorter %C
vim.cmd('args a.txt b.txt')
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'a', 'b', 'c', 'd', 'e' })
vim.cmd('2,4fold')
vim.wo.foldenable = true
vim.wo.foldcolumn = '2'
results.after_arglist_a = eval_case('%a|%C|', { use_statuscol_lnum = 2, highlights = true })

-- Restore signs + filetype on current buffer for remaining tests
vim.bo.filetype = 'javascript'
vim.fn.sign_place(1, 'g', 'S1', vim.api.nvim_get_current_buf(), { lnum = 2, priority = 10 })
vim.fn.sign_place(2, 'g', 'S2', vim.api.nvim_get_current_buf(), { lnum = 2, priority = 20 })

-- 6. Multibyte UTF-8 fillchars for foldcolumn after %s and %y
vim.opt.fillchars = { foldopen = '▾', foldclose = '▸', foldsep = '│' }
vim.wo.signcolumn = 'yes:2'
vim.wo.foldcolumn = '2'
results.utf8_fillchars_after_sign = eval_case('%s|%C|', { use_statuscol_lnum = 2, highlights = true })
vim.wo.foldcolumn = '1'
results.utf8_fillchars_after_filetype = eval_case('%y|%C|', { use_statuscol_lnum = 2, highlights = true })
vim.opt.fillchars = {}

-- 7. Reverse order: longer %C (foldcolumn=5) followed by shorter %s (signcolumn=yes:1)
vim.wo.foldcolumn = '5'
vim.wo.signcolumn = 'yes:1'
results.reverse_long_fold_then_sign = eval_case('%C|%s|', { use_statuscol_lnum = 2, highlights = true })
results.reverse_long_fold_then_empty_sign = eval_case('%C|%s|', { use_statuscol_lnum = 3, highlights = true })

-- 8. %l with signcolumn=number (draw_sign path) followed by %C
vim.wo.signcolumn = 'number'
vim.wo.foldcolumn = '1'
results.signcolumn_number_l_then_C = eval_case('%l|%C|', { use_statuscol_lnum = 2, highlights = true })

-- 9. Width modifiers on %C after %s
vim.wo.signcolumn = 'yes:2'
vim.wo.foldcolumn = '2'
results.width_modifiers_after_sign = eval_case('%s|%5C|%-5C|%.1C|', { use_statuscol_lnum = 2, highlights = true })

local f = assert(io.open(out_path, 'w'))
f:write(vim.json.encode(results))
f:close()
"""


def find_nvim() -> str | None:
    pinned = Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"
    if pinned.is_file():
        return str(pinned)
    return oracle_path()


def run_editor(bin_path: str, is_rvi: bool) -> dict:
    env = editor_env(bin_path)

    with tempfile.TemporaryDirectory() as tmp:
        script_path = os.path.join(tmp, "repro.lua")
        out_path = os.path.join(tmp, "out.json")
        Path(script_path).write_text(LUA_SCRIPT, encoding="utf-8")
        proc = subprocess.run(
            [
                bin_path,
                "--clean",
                "-i",
                "NONE",
                "--headless",
                "-c",
                f"lua assert(loadfile({json.dumps(script_path)}))({json.dumps(out_path)})",
                "-c",
                "qa!",
            ],
            capture_output=True,
            text=True,
            env=env,
            timeout=15,
        )
        if proc.returncode != 0 or not os.path.exists(out_path):
            raise RuntimeError(
                f"{bin_path} failed (rc={proc.returncode}): stdout={proc.stdout!r} stderr={proc.stderr!r}"
            )
        return json.loads(Path(out_path).read_text(encoding="utf-8"))


def main() -> int:
    rvi_path = sys.argv[1] if len(sys.argv) > 1 else str(DEFAULT_RVI)
    if not os.path.isfile(rvi_path):
        print(f"FAIL: rvi binary not found at {rvi_path}", file=sys.stderr)
        return 1

    nvim_path = find_nvim()
    if not nvim_path:
        print("SKIP: oracle nvim binary not found", file=sys.stderr)
        return 0

    nvim_res = run_editor(nvim_path, is_rvi=False)
    rvi_res = run_editor(rvi_path, is_rvi=True)

    failed = 0
    total = len(nvim_res)
    for name in sorted(nvim_res):
        expected = nvim_res[name]
        actual = rvi_res.get(name)
        if actual != expected:
            failed += 1
            print(f"FAIL [{name}]:\n  nvim: {expected}\n  rvi : {actual}", file=sys.stderr)

    if failed:
        print(f"FAIL: {failed}/{total} statusline NUL-termination cases mismatched", file=sys.stderr)
        return 1

    print(f"PASS: statusline_nul_termination_parity ({total}/{total} cases == nvim)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
