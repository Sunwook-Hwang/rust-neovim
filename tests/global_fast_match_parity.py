#!/usr/bin/env python3
"""Parity tests for :global / :vglobal anchored & literal fast-match paths against pinned Neovim 0.12.6."""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
RVIM = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim"
ORACLE = Path(os.environ.get("NVIM_0126") or Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")

LUA_TEST = r"""
local a = vim.api
local fn = vim.fn
local out = {}

local function setup_buf(lines)
  vim.cmd('enew!')
  vim.bo.swapfile = false
  local b = a.nvim_get_current_buf()
  a.nvim_buf_set_lines(b, 0, -1, false, lines)
  vim.o.undolevels = vim.o.undolevels
  vim.o.ignorecase = false
  vim.o.smartcase = false
  vim.o.magic = true
  return b
end

-- 1. Suffix (:g/needle_99$/d) with registers, undo/redo, marks, extmarks, and message
do
  local lines = {
    'alpha one needle_99',
    'beta two needle_99 extra',
    '한글 세번째 needle_99',
    'keep four',
    'gamma five needle_99',
    'keep six',
  }
  local b = setup_buf(lines)
  local ns = a.nvim_create_namespace('global_parity_ns')
  a.nvim_buf_set_extmark(b, ns, 0, 2, { end_row = 0, end_col = 5, hl_group = 'Comment' })
  a.nvim_buf_set_extmark(b, ns, 3, 0, { end_row = 3, end_col = 4, hl_group = 'String' })
  a.nvim_buf_set_extmark(b, ns, 5, 0, { end_row = 5, end_col = 4, hl_group = 'Type' })
  a.nvim_buf_set_mark(b, 'a', 4, 2, {})
  fn.setreg('a', '')

  local msg = fn.execute('g/needle_99$/d')
  local after_lines = a.nvim_buf_get_lines(b, 0, -1, false)
  local reg_unnamed = fn.getreg('"')
  local reg_1 = fn.getreg('1')
  local mark_a = a.nvim_buf_get_mark(b, 'a')
  local em_after = a.nvim_buf_get_extmarks(b, ns, 0, -1, { details = true })
  local cursor_after = a.nvim_win_get_cursor(0)

  vim.cmd('silent undo')
  local after_undo = a.nvim_buf_get_lines(b, 0, -1, false)
  local em_undo = a.nvim_buf_get_extmarks(b, ns, 0, -1, { details = true })
  local mark_a_undo = a.nvim_buf_get_mark(b, 'a')

  vim.cmd('silent redo')
  local after_redo = a.nvim_buf_get_lines(b, 0, -1, false)

  -- Named register append via :g/needle_99$/d A
  vim.cmd('silent undo')
  fn.setreg('a', '')
  vim.cmd('silent g/needle_99$/d A')
  local reg_a = fn.getreg('a')

  out.suffix = {
    msg = msg,
    after_lines = after_lines,
    reg_unnamed = reg_unnamed,
    reg_1 = reg_1,
    reg_a = reg_a,
    mark_a = mark_a,
    mark_a_undo = mark_a_undo,
    em_after = em_after,
    em_undo = em_undo,
    cursor_after = cursor_after,
    undo_exact = vim.deep_equal(after_undo, lines),
    redo_exact = vim.deep_equal(after_redo, after_lines),
  }
end

-- 2. Prefix (^prefix_), Exact (^exact_only$), Contains (mid_hit), Inverted (:v), :g//d reuse
do
  local b = setup_buf({
    'prefix_1 keep',
    '  prefix_2 indented',
    'exact_only',
    'exact_only extra',
    'foo mid_hit bar',
    'keep_me',
    'prefix_\204\129 combining_after_underscore',
    'mid_hit\204\129 combining_after_t',
  })
  vim.cmd('silent g/^prefix_/d')
  local after_prefix = a.nvim_buf_get_lines(b, 0, -1, false)

  vim.cmd('silent g/^exact_only$/d')
  local after_exact = a.nvim_buf_get_lines(b, 0, -1, false)

  vim.cmd('silent g/mid_hit/d')
  local after_contains = a.nvim_buf_get_lines(b, 0, -1, false)

  vim.cmd('silent v/keep_me$/d')
  local after_v = a.nvim_buf_get_lines(b, 0, -1, false)

  -- Reuse last search pattern (:g//d)
  local b2 = setup_buf({ 'one keep_me', 'two other', 'three keep_me' })
  vim.cmd('silent g//d')
  local after_reuse = a.nvim_buf_get_lines(b2, 0, -1, false)

  out.variants = {
    after_prefix = after_prefix,
    after_exact = after_exact,
    after_contains = after_contains,
    after_v = after_v,
    after_reuse = after_reuse,
  }
end

-- 3. ignorecase / smartcase / \c / \C / nomagic / not-found & every-line messages
do
  local b = setup_buf({ 'Needle_99', 'needle_99', 'other' })
  vim.o.ignorecase = true
  vim.cmd('silent g/needle_99$/d')
  local ic_lines = a.nvim_buf_get_lines(b, 0, -1, false)

  local b2 = setup_buf({ 'Needle_99', 'needle_99', 'other' })
  vim.o.ignorecase = true
  vim.o.smartcase = true
  vim.cmd('silent g/Needle_99$/d')
  local scs_lines = a.nvim_buf_get_lines(b2, 0, -1, false)

  local b3 = setup_buf({ 'a.b$', 'axb$', 'a.b' })
  vim.o.magic = false
  vim.cmd('silent g/a.b$/d')
  local nomagic_lines = a.nvim_buf_get_lines(b3, 0, -1, false)

  local b4 = setup_buf({ 'aaa', 'bbb' })
  local msg_not_found = fn.execute('g/zzz$/d')
  local msg_every = fn.execute('v/zzz$/d')

  out.options_and_msgs = {
    ic_lines = ic_lines,
    scs_lines = scs_lines,
    nomagic_lines = nomagic_lines,
    msg_not_found = msg_not_found,
    msg_every = msg_every,
  }
end

-- 4. Interrupt via Ctrl-C during large :g/needle_99$/d
do
  local lines = {}
  for i = 1, 20000 do
    lines[i] = string.format('row %05d needle_%d', i, i % 100)
  end
  local b = setup_buf(lines)
  local timer = assert(vim.uv.new_timer())
  timer:start(1, 0, function()
    a.nvim_input(string.char(3))
  end)
  local ok = pcall(vim.cmd, 'silent g/needle_99$/d')
  timer:close()
  local remaining = a.nvim_buf_line_count(b)
  out.interrupt = {
    valid_count = remaining > 0 and remaining <= 20000,
    no_crash = type(ok) == 'boolean',
  }
end

fn.writefile({ vim.json.encode(out) }, vim.env.OUT_PATH)
"""


def run_editor(binary: Path, vimruntime: Path | None = None) -> dict:
    with tempfile.TemporaryDirectory(prefix="global-fast-parity-") as tmp:
        out_path = Path(tmp) / "out.json"
        script_path = Path(tmp) / "test.lua"
        script_path.write_text(LUA_TEST)
        env = editor_env(binary)
        if vimruntime is not None and vimruntime.is_dir():
            env["VIMRUNTIME"] = str(vimruntime)
        env["OUT_PATH"] = str(out_path)
        res = subprocess.run(
            [str(binary), "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-l", str(script_path)],
            env=env,
            capture_output=True,
            text=True,
            timeout=20,
        )
        if res.returncode != 0 or not out_path.is_file():
            raise RuntimeError(f"{binary} failed rc={res.returncode} stderr={res.stderr!r}")
        return json.loads(out_path.read_text())


def main() -> int:
    rvim_out = run_editor(RVIM, vimruntime=ROOT / "runtime")
    if ORACLE.is_file():
        nvim_out = run_editor(ORACLE)
        if rvim_out != nvim_out:
            for key in sorted(set(rvim_out) | set(nvim_out)):
                if rvim_out.get(key) != nvim_out.get(key):
                    print(f"FAIL {key} mismatch:")
                    print("  nvim:", json.dumps(nvim_out.get(key))[:600])
                    print("  rvim:", json.dumps(rvim_out.get(key))[:600])
            return 1
        print("PASS global_fast_match_parity (exact match with nvim 0.12.6)")
    else:
        assert rvim_out["suffix"]["undo_exact"] is True
        assert rvim_out["suffix"]["redo_exact"] is True
        assert rvim_out["interrupt"]["valid_count"] is True
        print("PASS global_fast_match_parity (standalone; no oracle)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
