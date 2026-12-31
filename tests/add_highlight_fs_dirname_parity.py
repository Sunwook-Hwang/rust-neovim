#!/usr/bin/env python3
"""Parity tests for nvim_buf_add_highlight (marktree_put / maps u64/u32 / decor redraw)
and vim.fs.dirname against pinned Neovim 0.12.6.
"""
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
local out = {}

-- 1. nvim_buf_add_highlight: high-volume same-range + splits + mixed ranges + errors + edits
do
  vim.cmd('enew!')
  vim.bo.swapfile = false
  local b = a.nvim_get_current_buf()
  a.nvim_buf_set_lines(b, 0, -1, false, {
    'alpha beta gamma delta epsilon',
    'second line here',
    'third line here',
  })
  local ns = a.nvim_create_namespace('hl_parity_ns')

  -- 320 overlapping highlights across same/nested/multi-line ranges to exercise
  -- multi-level B-tree splits, bubble_up, intersect_add/sub/common/merge, and unintersect_node.
  local ret_ns = {}
  local hl_groups = {'Comment', 'String', 'Identifier', 'Type'}
  for i = 1, 240 do
    local r = a.nvim_buf_add_highlight(b, ns, hl_groups[(i % 4) + 1], 0, 0, 5)
    if i == 1 or i == 120 or i == 240 then
      ret_ns[#ret_ns + 1] = r == ns
    end
  end
  for i = 1, 40 do
    a.nvim_buf_add_highlight(b, ns, 'Constant', 0, 1, 10)
    a.nvim_buf_add_highlight(b, ns, 'Statement', 0, 2, 4)
  end
  -- Multi-line overlapping extmarks + explicit low/high IDs (out-of-order intersection IDs)
  local ml_ids = {}
  for i = 1, 10 do
    ml_ids[i] = a.nvim_buf_set_extmark(b, ns, 0, 0, {
      end_row = 2,
      end_col = 5,
      hl_group = 'Special',
    })
  end
  -- col_end = -1 (to EOL), empty hl_group (no-op), line past EOF (no-op), auto ns = -1
  local auto_ns = a.nvim_buf_add_highlight(b, -1, 'String', 1, 0, -1)
  local empty_hl = a.nvim_buf_add_highlight(b, ns, '', 0, 0, 3)
  local past_eof = a.nvim_buf_add_highlight(b, ns, 'Comment', 100, 0, 3)
  -- Mix with extmark virt_text & sign on same buffer
  local em_id = a.nvim_buf_set_extmark(b, ns, 2, 0, {
    end_row = 2,
    end_col = 5,
    hl_group = 'WarningMsg',
    virt_text = {{'VT', 'Comment'}},
  })
  local marks_before = a.nvim_buf_get_extmarks(b, ns, 0, -1, {details = true})
  local overlap_mid = a.nvim_buf_get_extmarks(b, ns, {0, 3}, {0, 3}, {overlap = true, details = true})
  local inspect_before = vim.inspect_pos(b, 0, 3)
  local auto_marks = a.nvim_buf_get_extmarks(b, auto_ns, 0, -1, {details = true})

  -- Delete a mix of marks (exercises unintersect_node and node merge / intersect_merge)
  local deleted_ok = {}
  for i = 1, #marks_before, 7 do
    deleted_ok[#deleted_ok + 1] = a.nvim_buf_del_extmark(b, ns, marks_before[i][1])
  end
  local overlap_after_del = a.nvim_buf_get_extmarks(b, ns, {0, 3}, {0, 3}, {overlap = true, details = true})
  local inspect_after_del = vim.inspect_pos(b, 0, 3)

  -- Edit line 0 to verify marktree intersection & splice consistency
  a.nvim_buf_set_text(b, 0, 2, 0, 4, {'XYZ'})
  local marks_after_edit = a.nvim_buf_get_extmarks(b, ns, 0, -1, {details = true})
  local inspect_after_edit = vim.inspect_pos(b, 0, 3)

  -- Clear namespace and verify empty
  a.nvim_buf_clear_namespace(b, ns, 0, -1)
  local marks_after_clear = a.nvim_buf_get_extmarks(b, ns, 0, -1, {details = true})
  local inspect_after_clear = vim.inspect_pos(b, 0, 3)

  -- Real screen highlight rendering check (add 250 overlapping highlights -> redraw -> clear -> redraw)
  a.nvim_set_hl(0, 'AddHlRenderTest', {fg = '#ff0000', bold = true})
  vim.cmd('redraw!')
  local attr_before = vim.fn.screenattr(1, 1)
  for _ = 1, 250 do
    a.nvim_buf_add_highlight(b, ns, 'AddHlRenderTest', 0, 0, 5)
  end
  vim.cmd('redraw!')
  local attr_in_hl = vim.fn.screenattr(1, 1)
  local attr_out_hl = vim.fn.screenattr(1, 7)
  a.nvim_buf_clear_namespace(b, ns, 0, -1)
  vim.cmd('redraw!')
  local attr_restored = vim.fn.screenattr(1, 1)

  -- Error cases
  local errs = {}
  for _, fn_call in ipairs({
    function() a.nvim_buf_add_highlight(b, ns, 'Comment', -1, 0, 5) end,
    function() a.nvim_buf_add_highlight(b, ns, 'Comment', 0, -1, 5) end,
    function() a.nvim_buf_add_highlight(999999, ns, 'Comment', 0, 0, 5) end,
  }) do
    local ok, err = pcall(fn_call)
    errs[#errs + 1] = {ok, ok and '' or tostring(err):gsub('^[^:]+:%d+: ', '')}
  end

  local function inspect_hl_summary(insp)
    local groups = {}
    for _, m in ipairs(insp.extmarks or {}) do
      if m.opts and m.opts.hl_group then
        groups[#groups + 1] = m.opts.hl_group
      end
    end
    table.sort(groups)
    return {#(insp.extmarks or {}), groups[1], groups[#groups]}
  end

  out.add_highlight = {
    ret_ns = ret_ns,
    auto_ns_pos = auto_ns > 0,
    empty_hl_eq = empty_hl == ns,
    past_eof_eq = past_eof == ns,
    em_id = em_id,
    count_before = #marks_before,
    overlap_mid_count = #overlap_mid,
    overlap_after_del_count = #overlap_after_del,
    deleted_count = #deleted_ok,
    inspect_before = inspect_hl_summary(inspect_before),
    inspect_after_del = inspect_hl_summary(inspect_after_del),
    inspect_after_edit = inspect_hl_summary(inspect_after_edit),
    inspect_after_clear = inspect_hl_summary(inspect_after_clear),
    first_before = marks_before[1],
    last_before = marks_before[#marks_before],
    auto_marks = auto_marks,
    count_after_edit = #marks_after_edit,
    first_after_edit = marks_after_edit[1],
    last_after_edit = marks_after_edit[#marks_after_edit],
    count_after_clear = #marks_after_clear,
    render_hl_applied = attr_in_hl ~= attr_before and attr_in_hl ~= attr_out_hl,
    render_hl_restored = attr_restored == attr_before,
    errs = errs,
  }
end

-- 2. vim.fs.dirname: exhaustive edge cases + validation + spy parity
do
  local cases = {
    '', '.', '..', 'foo', 'foo.txt',
    '/', '//', '///', '/a', '/a/', '/a//', '//a', '///a',
    'a/b', 'a/b/', 'a/b//', '/a/b/c', '/a/b/c/',
    '/tmp/a/b/sweep_sample.py', 'a/b/c/d',
    '/한글/경로/파일.lua', '/a\0/b', 'foo/bar baz/qux',
  }
  local mapped = {}
  for i, path in ipairs(cases) do
    mapped[i] = vim.fs.dirname(path)
  end
  local nil_res = vim.fs.dirname(nil) == nil

  -- Verify vim.validate is still invoked on non-nil input and skipped on nil
  local orig_validate = vim.validate
  local calls = 0
  vim.validate = function(...)
    calls = calls + 1
    return orig_validate(...)
  end
  local _ = vim.fs.dirname(nil)
  local calls_nil = calls
  local _ = vim.fs.dirname('/tmp/a/b/c')
  local calls_str = calls
  vim.validate = orig_validate

  -- Error cases
  local errs = {}
  for _, bad in ipairs({123, {}, true}) do
    local ok, err = pcall(vim.fs.dirname, bad)
    errs[#errs + 1] = {ok, ok and '' or tostring(err):gsub('^[^:]+:%d+: ', '')}
  end

  out.fs_dirname = {
    mapped = mapped,
    nil_res = nil_res,
    calls_nil = calls_nil,
    calls_str = calls_str,
    errs = errs,
  }
end

vim.fn.writefile({vim.json.encode(out)}, vim.env.OUT_PATH)
"""


def run_editor(binary: Path, vimruntime: Path | None = None) -> dict:
    with tempfile.TemporaryDirectory(prefix="addhl-dirname-") as tmp:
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
    rvim_runtime = ROOT / "runtime"
    rvim_out = run_editor(RVIM, vimruntime=rvim_runtime)
    if ORACLE.is_file():
        nvim_out = run_editor(ORACLE)
        if rvim_out != nvim_out:
            for key in sorted(set(rvim_out) | set(nvim_out)):
                if rvim_out.get(key) != nvim_out.get(key):
                    print(f"FAIL {key} mismatch:")
                    print("  nvim:", json.dumps(nvim_out.get(key))[:600])
                    print("  rvim:", json.dumps(rvim_out.get(key))[:600])
            return 1
        print("PASS add_highlight_fs_dirname_parity (exact match with nvim 0.12.6)")
    else:
        assert rvim_out["add_highlight"]["count_before"] == 331
        assert rvim_out["add_highlight"]["overlap_mid_count"] == 330
        assert rvim_out["add_highlight"]["count_after_clear"] == 0
        assert rvim_out["fs_dirname"]["calls_nil"] == 0
        assert rvim_out["fs_dirname"]["calls_str"] == 1
        print("PASS add_highlight_fs_dirname_parity (standalone; no oracle)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
