#!/usr/bin/env python3
"""Parity test for vim.diagnostic underline.show batch/single-line fast path.

Verifies exact parity with pinned upstream nvim 0.12.6 across:
  1. Overlapping diagnostics on the same line (different severities,
     severity_sort = true / { reverse = true }, _tags unnecessary + deprecated).
  2. Multiline diagnostics (ASCII and UTF-8).
  3. UTF-8 (Korean, combining marks, mid-UTF-8 byte offsets), tabs, empty lines,
     zero-width, reversed ranges, out-of-range col/end_col, and -1 end_col.
  4. Custom user diagnostic handlers alongside underline, vim.hl.range
     monkey-patch fallback, and nvim_buf_set_extmark monkey-patch non-aliasing.
  5. Post-edit display restoration (save_extmarks / restore_extmarks) after
     nvim_buf_set_lines and nvim_buf_set_text.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parent.parent
REOVIM = ROOT / "build" / "reovim" / "bin" / "nvim"
ORACLE = Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"

LUA_SCRIPT = r"""
local api = vim.api

local function snapshot_underline(buf, ns_id)
  local ns_obj = vim.diagnostic.get_namespace(ns_id)
  local u_ns = ns_obj.user_data.underline_ns
  if not u_ns then
    return {}
  end
  local marks = api.nvim_buf_get_extmarks(buf, u_ns, 0, -1, { details = true })
  local out = {}
  for _, m in ipairs(marks) do
    local d = m[4]
    out[#out + 1] = {
      row = m[2],
      col = m[3],
      end_row = d.end_row,
      end_col = d.end_col,
      hl_group = d.hl_group,
      priority = d.priority,
    }
  end
  table.sort(out, function(a, b)
    if a.row ~= b.row then return a.row < b.row end
    if a.col ~= b.col then return a.col < b.col end
    if a.end_row ~= b.end_row then return a.end_row < b.end_row end
    if a.end_col ~= b.end_col then return a.end_col < b.end_col end
    if (a.hl_group or '') ~= (b.hl_group or '') then
      return (a.hl_group or '') < (b.hl_group or '')
    end
    return (a.priority or 0) < (b.priority or 0)
  end)
  return out
end

local results = {}

-- Case 1: Overlapping + severity_sort + _tags (unnecessary, deprecated)
do
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, {
    'local alpha_beta_gamma = compute(1, 2, 3)',
    'local second_line_text = helper(4, 5)',
  })
  local ns = api.nvim_create_namespace('diag_case1')
  local diags = {
    { lnum = 0, col = 6, end_lnum = 0, end_col = 22, severity = vim.diagnostic.severity.WARN, message = 'outer' },
    { lnum = 0, col = 12, end_lnum = 0, end_col = 16, severity = vim.diagnostic.severity.ERROR, message = 'inner',
      _tags = { unnecessary = true, deprecated = true } },
    { lnum = 0, col = 6, end_lnum = 0, end_col = 11, severity = vim.diagnostic.severity.HINT, message = 'prefix',
      _tags = { unnecessary = true } },
    { lnum = 1, col = 0, end_lnum = 1, end_col = 37, severity = vim.diagnostic.severity.INFO, message = 'full' },
  }
  vim.diagnostic.config({ underline = true, virtual_text = false, signs = false, severity_sort = true })
  vim.diagnostic.set(ns, buf, diags)
  results.case1_sort = snapshot_underline(buf, ns)

  vim.diagnostic.config({ underline = true, virtual_text = false, signs = false, severity_sort = { reverse = true } })
  vim.diagnostic.set(ns, buf, diags)
  results.case1_sort_rev = snapshot_underline(buf, ns)
end

-- Case 2: Multiline diagnostics (ASCII and UTF-8)
do
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, {
    'first line ascii',
    '가나다라 한글 테스트',
    'third line end',
    'fourth line',
  })
  local ns = api.nvim_create_namespace('diag_case2')
  vim.diagnostic.config({ underline = true, virtual_text = false, signs = false, severity_sort = false })
  vim.diagnostic.set(ns, buf, {
    { lnum = 0, col = 6, end_lnum = 2, end_col = 5, severity = vim.diagnostic.severity.ERROR, message = 'multi1' },
    { lnum = 1, col = 3, end_lnum = 3, end_col = 6, severity = vim.diagnostic.severity.WARN, message = 'multi_utf8' },
  })
  results.case2_multiline = snapshot_underline(buf, ns)
end

-- Case 3: UTF-8 (Korean, combining marks, mid-UTF-8 byte offsets), tabs, empty,
-- zero-width, reversed, out-of-range col/end_col, -1 end_col
do
  local buf = api.nvim_create_buf(false, true)
  local combining = 'e\204\129x_after' -- e + U+0301 + x_after
  api.nvim_buf_set_lines(buf, 0, -1, false, {
    '가나다라',          -- 0: 12 bytes
    'abc가나다xyz',      -- 1: ASCII + Korean + ASCII
    combining,           -- 2: combining mark
    'a\tb\tc',           -- 3: tabs
    '',                  -- 4: empty line
    'short',             -- 5: edge cols
  })
  local ns = api.nvim_create_namespace('diag_case3')
  vim.diagnostic.config({ underline = true, virtual_text = false, signs = false, severity_sort = false })
  vim.diagnostic.set(ns, buf, {
    -- Korean full & mid-byte
    { lnum = 0, col = 0, end_lnum = 0, end_col = 6, severity = 1, message = 'kr_exact' },
    { lnum = 0, col = 1, end_lnum = 0, end_col = 5, severity = 2, message = 'kr_mid' },
    -- ASCII before Korean, ASCII after Korean, spanning Korean
    { lnum = 1, col = 0, end_lnum = 1, end_col = 3, severity = 1, message = 'pre_kr' },
    { lnum = 1, col = 12, end_lnum = 1, end_col = 15, severity = 2, message = 'post_kr' },
    { lnum = 1, col = 1, end_lnum = 1, end_col = 14, severity = 3, message = 'span_kr' },
    -- Combining mark: ending right before combining mark vs after combining mark
    { lnum = 2, col = 0, end_lnum = 2, end_col = 1, severity = 1, message = 'comb_split' },
    { lnum = 2, col = 0, end_lnum = 2, end_col = 3, severity = 2, message = 'comb_whole' },
    { lnum = 2, col = 3, end_lnum = 2, end_col = 10, severity = 3, message = 'comb_tail' },
    -- Tabs
    { lnum = 3, col = 0, end_lnum = 3, end_col = 3, severity = 4, message = 'tab' },
    -- Empty line
    { lnum = 4, col = 0, end_lnum = 4, end_col = 0, severity = 1, message = 'empty' },
    -- Zero-width, reversed, out-of-range col, out-of-range end_col, -1 end_col
    { lnum = 5, col = 2, end_lnum = 5, end_col = 2, severity = 1, message = 'zero' },
    { lnum = 5, col = 4, end_lnum = 5, end_col = 1, severity = 2, message = 'rev' },
    { lnum = 5, col = 99, end_lnum = 5, end_col = 105, severity = 3, message = 'oor_col' },
    { lnum = 5, col = 1, end_lnum = 5, end_col = 99, severity = 4, message = 'oor_end' },
    { lnum = 5, col = 1, end_lnum = 5, end_col = -1, severity = 1, message = 'neg1_end' },
  })
  results.case3_utf8_edges = snapshot_underline(buf, ns)
end

-- Case 4: Custom user handler + vim.hl.range monkey-patch + nvim_buf_set_extmark monkey-patch
do
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, {
    'local foo = bar + baz',
    'local qux = quux',
  })
  local ns = api.nvim_create_namespace('diag_case4')
  local custom_seen = 0
  vim.diagnostic.handlers.my_custom_test = {
    show = function(ns_id, _, diagnostics)
      if ns_id == ns then
        custom_seen = custom_seen + #diagnostics
      end
    end,
    hide = function() end,
  }
  vim.diagnostic.config({ underline = true, virtual_text = false, signs = false, my_custom_test = true })
  local diags = {
    { lnum = 0, col = 6, end_lnum = 0, end_col = 9, severity = 1, message = 'a' },
    { lnum = 1, col = 6, end_lnum = 1, end_col = 9, severity = 2, message = 'b' },
  }
  vim.diagnostic.set(ns, buf, diags)
  results.case4_custom_seen = custom_seen
  results.case4_marks = snapshot_underline(buf, ns)

  -- Monkey-patch vim.hl.range: must be invoked instead of fast path
  local orig_range = vim.hl.range
  local hl_range_calls = 0
  vim.hl.range = function(...)
    hl_range_calls = hl_range_calls + 1
    return orig_range(...)
  end
  vim.diagnostic.set(ns, buf, diags)
  vim.hl.range = orig_range
  results.case4_hl_range_calls = hl_range_calls
  results.case4_marks_after_patch = snapshot_underline(buf, ns)

  -- Monkey-patch nvim_buf_set_extmark: recorded opts tables must not alias
  local orig_set = api.nvim_buf_set_extmark
  local captured_hls = {}
  local captured_opts = {}
  api.nvim_buf_set_extmark = function(b, n, r, c, o)
    captured_opts[#captured_opts + 1] = o
    return orig_set(b, n, r, c, o)
  end
  vim.diagnostic.set(ns, buf, diags)
  api.nvim_buf_set_extmark = orig_set
  for _, o in ipairs(captured_opts) do
    if o.hl_group then
      captured_hls[#captured_hls + 1] = o.hl_group
    end
  end
  results.case4_captured_hls = captured_hls
  vim.diagnostic.handlers.my_custom_test = nil
end

-- Case 5: Post-edit display restoration (save_extmarks / restore_extmarks)
do
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, {
    'line zero alpha',
    'line one beta',
    'line two gamma',
    'line three delta',
  })
  local ns = api.nvim_create_namespace('diag_case5')
  vim.diagnostic.config({ underline = true, virtual_text = false, signs = false })
  vim.diagnostic.set(ns, buf, {
    { lnum = 0, col = 5, end_lnum = 0, end_col = 9, severity = 1, message = 'm0' },
    { lnum = 1, col = 5, end_lnum = 1, end_col = 8, severity = 2, message = 'm1' },
    { lnum = 2, col = 5, end_lnum = 2, end_col = 8, severity = 3, message = 'm2' },
    { lnum = 3, col = 5, end_lnum = 3, end_col = 10, severity = 4, message = 'm3' },
  })
  results.case5_before_edit = snapshot_underline(buf, ns)

  -- Replace line 1 via nvim_buf_set_lines (triggers on_lines -> restore_extmarks)
  api.nvim_buf_set_lines(buf, 1, 2, false, { 'line one UPDATED' })
  results.case5_after_set_lines = snapshot_underline(buf, ns)

  -- Edit line 2 via nvim_buf_set_text
  api.nvim_buf_set_text(buf, 2, 5, 2, 8, { 'TWO' })
  results.case5_after_set_text = snapshot_underline(buf, ns)
end

io.write(vim.json.encode(results) .. '\n')
"""


def run_nvim(bin_path: Path, is_reovim: bool) -> dict:
    with tempfile.NamedTemporaryFile("w", suffix=".lua", delete=False) as tf:
        tf.write(LUA_SCRIPT)
        script_path = tf.name
    try:
        env = editor_env(bin_path)
        proc = subprocess.run(
            [str(bin_path), "--headless", "-u", "NONE", "-n", "--cmd", "set shadafile=NONE", "-l", script_path],
            capture_output=True,
            text=True,
            env=env,
            check=True,
        )
        lines = [line for line in proc.stdout.splitlines() if line.strip()]
        return json.loads(lines[-1])
    finally:
        os.unlink(script_path)


def main() -> int:
    reovim = Path(sys.argv[1]) if len(sys.argv) > 1 else REOVIM
    if not reovim.is_file():
        print(f"SKIP: reovim binary not found at {reovim}", file=sys.stderr)
        return 1

    got = run_nvim(reovim, is_reovim=True)

    # Sanity assertions independent of oracle
    assert got["case4_custom_seen"] == 2, f"custom handler saw {got['case4_custom_seen']}"
    assert got["case4_hl_range_calls"] == 2, f"monkey-patched vim.hl.range calls={got['case4_hl_range_calls']}"
    assert got["case4_marks"] == got["case4_marks_after_patch"], "marks differed between fast path and vim.hl.range"
    assert got["case4_captured_hls"] == ["DiagnosticUnderlineError", "DiagnosticUnderlineWarn"], (
        f"unexpected captured_hls: {got['case4_captured_hls']}"
    )

    if ORACLE.is_file():
        exp = run_nvim(ORACLE, is_reovim=False)
        for key in sorted(exp.keys()):
            if got.get(key) != exp[key]:
                print(f"MISMATCH on {key}:", file=sys.stderr)
                print(f"  expected (nvim 0.12.6): {json.dumps(exp[key], ensure_ascii=False)}", file=sys.stderr)
                print(f"  got      (reovim):      {json.dumps(got.get(key), ensure_ascii=False)}", file=sys.stderr)
                return 1
        print("PASS: diagnostic_underline_fast_parity (exact match with nvim 0.12.6)")
    else:
        print("PASS: diagnostic_underline_fast_parity (self-check only; oracle absent)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
