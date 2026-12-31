#!/usr/bin/env python3
"""Parity & regression test for literal :%s fast path vs nvim 0.12.6:
- Error/state gates: nomodifiable (E21), readonly, textlock (E565), cmdwin, E486, /e
- Dense 2000-line :%s/foo/BARBAZ/g (triggers batched undo save) + :undo + :redo + undotree()
- Marks ('[, '], user marks 'a/'b, cursor) & per-match extmark_splice parity (right_gravity=true/false)
- nvim_buf_attach on_bytes + on_lines callback event counts & exact args parity
- 'gdefault' toggling (default-all vs /g-inverts)
- Count & range forms (:2,3s, :.,+1s, :'a,'bs, trailing count :2s/.../g 2, /n count-only)
- & and ~ in replacement (literal &, ~ previous replacement, \\&\\~ escaped, /i, combining marks)
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))


def run_probe(binary: Path, runtime: Path | None, tmp: Path, tag: str) -> dict:
    out_json = tmp / f"{tag}.json"
    script = tmp / f"{tag}.lua"
    script.write_text(
        f"""
local api = vim.api
local fn = vim.fn

local function err_msg(f)
  local ok, err = pcall(f)
  if ok then return 'OK' end
  return tostring(err):gsub('^.-:%d+: ', '')
end

-- 1. Multi-match marks/extmarks + on_bytes / on_lines event counts & args (exact #103 trap check)
local b1 = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(b1)
api.nvim_buf_set_lines(b1, 0, -1, false, {{
  'xx foo mid foo tail',
  'no match here',
  'foo1 foo2 foo3',
  '한글 foo é foo',
}})
vim.o.undolevels = vim.o.undolevels
api.nvim_buf_set_mark(b1, 'a', 1, 8, {{}})
api.nvim_buf_set_mark(b1, 'b', 3, 5, {{}})
local ns = api.nvim_create_namespace('sub100k_em')
-- Place extmarks before match 1 (col 1), inside match 1 (col 4), between matches (col 8), after match 2 (col 16)
local em_ids = {{
  api.nvim_buf_set_extmark(b1, ns, 0, 1, {{ right_gravity = true }}),
  api.nvim_buf_set_extmark(b1, ns, 0, 4, {{ right_gravity = false }}),
  api.nvim_buf_set_extmark(b1, ns, 0, 8, {{ right_gravity = true }}),
  api.nvim_buf_set_extmark(b1, ns, 0, 16, {{ right_gravity = false }}),
  api.nvim_buf_set_extmark(b1, ns, 2, 5, {{ right_gravity = true }}),
}}
local on_bytes_ev = {{}}
local on_lines_ev = {{}}
api.nvim_buf_attach(b1, false, {{
  on_bytes = function(_, _, _, sr, sc, _, oer, oec, ob, ner, nec, nb)
    on_bytes_ev[#on_bytes_ev + 1] = {{ sr, sc, oer, oec, ob, ner, nec, nb }}
  end,
  on_lines = function(_, _, _, first, last, new_last, bytecount)
    on_lines_ev[#on_lines_ev + 1] = {{ first, last, new_last, bytecount }}
  end,
}})
vim.cmd('%s/foo/BARBAZ/g')
local b1_after = api.nvim_buf_get_lines(b1, 0, -1, false)
local b1_marks = {{
  open = api.nvim_buf_get_mark(b1, '['),
  close = api.nvim_buf_get_mark(b1, ']'),
  a = api.nvim_buf_get_mark(b1, 'a'),
  b = api.nvim_buf_get_mark(b1, 'b'),
  cur = api.nvim_win_get_cursor(0),
}}
local b1_extmarks = {{}}
for _, id in ipairs(em_ids) do
  b1_extmarks[#b1_extmarks + 1] = api.nvim_buf_get_extmark_by_id(b1, ns, id, {{}})
end
vim.cmd('undo')
local b1_undone = api.nvim_buf_get_lines(b1, 0, -1, false)
vim.cmd('redo')
local b1_redone = api.nvim_buf_get_lines(b1, 0, -1, false)

-- 2. Dense 2000-line :%s (triggers batched undo save) + partial non-matching lines + undo/redo content
local b2 = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(b2)
local dense = {{}}
for i = 1, 2000 do
  if i % 50 == 0 then
    dense[i] = ('skip line %04d'):format(i)
  else
    dense[i] = ('line %04d alpha alpha end'):format(i)
  end
end
api.nvim_buf_set_lines(b2, 0, -1, false, dense)
vim.o.undolevels = vim.o.undolevels
vim.cmd('%s/alpha/BETA/g')
local b2_after_all = api.nvim_buf_get_lines(b2, 0, -1, false)
local b2_sample = {{
  b2_after_all[1],
  b2_after_all[50],
  b2_after_all[1999],
  b2_after_all[2000],
}}
local b2_marks = {{
  open = api.nvim_buf_get_mark(b2, '['),
  close = api.nvim_buf_get_mark(b2, ']'),
  cur = api.nvim_win_get_cursor(0),
  undo_seq = fn.undotree().seq_cur,
}}
vim.cmd('undo')
local b2_undone_exact = true
local b2_all_undone = api.nvim_buf_get_lines(b2, 0, -1, false)
for i = 1, 2000 do
  if b2_all_undone[i] ~= dense[i] then
    b2_undone_exact = false
    break
  end
end
vim.cmd('redo')
local b2_redone_exact = true
local b2_all_redone = api.nvim_buf_get_lines(b2, 0, -1, false)
for i = 1, 2000 do
  if b2_all_redone[i] ~= b2_after_all[i] then
    b2_redone_exact = false
    break
  end
end

-- 2b. Sparse/above-threshold undo on_lines listener parity (120 lines, hits at 1..17 and 101)
local b2u = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(b2u)
local sparse_lines = {{}}
for i = 1, 120 do
  if i <= 17 or i == 101 then
    sparse_lines[i] = 'hit line'
  else
    sparse_lines[i] = 'plain'
  end
end
api.nvim_buf_set_lines(b2u, 0, -1, false, sparse_lines)
vim.o.undolevels = vim.o.undolevels
local undo_on_lines_ev = {{}}
api.nvim_buf_attach(b2u, false, {{
  on_lines = function(_, _, _, first, last, new_last, bytecount)
    undo_on_lines_ev[#undo_on_lines_ev + 1] = {{ first, last, new_last, bytecount }}
  end,
}})
vim.cmd('%s/hit/longer/g')
undo_on_lines_ev = {{}}
vim.cmd('undo')
local undo_on_lines_after = undo_on_lines_ev

-- 2d. Bug #14: chunked undo (consecutive_matches >= 4, no listener during :%s) must NOT
-- pre-save trailing non-matching lines (preserves '] mark, change count, and post-attach on_lines).
local b2d = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(b2d)
local b2d_lines = {{}}
for i = 1, 100 do
  b2d_lines[i] = (i <= 5) and ('foo_' .. i) or ('keep_' .. i)
end
api.nvim_buf_set_lines(b2d, 0, -1, false, b2d_lines)
vim.o.undolevels = vim.o.undolevels
vim.cmd('%s/foo/bar/g')
local b2d_undo_on_lines = {{}}
api.nvim_buf_attach(b2d, false, {{
  on_lines = function(_, _, _, first, last, new_last)
    b2d_undo_on_lines[#b2d_undo_on_lines + 1] = {{ first, last, new_last }}
  end,
}})
vim.cmd('undo')
local b2d_end_mark = fn.getpos("']")

-- 2c. Cursor inside on_bytes callback & undo from non-matching start row (fixer-cx #1490 repros)
local b2c = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(b2c)
api.nvim_buf_set_lines(b2c, 0, -1, false, {{ 'before row', '  hit hit', 'skip row', '  hit' }})
vim.o.undolevels = vim.o.undolevels
api.nvim_win_set_cursor(0, {{ 1, 6 }})
local on_bytes_cursors = {{}}
local b2c_undo_on_lines = {{}}
api.nvim_buf_attach(b2c, false, {{
  on_bytes = function(_, _, _, row, col)
    on_bytes_cursors[#on_bytes_cursors + 1] = {{ row, col, api.nvim_win_get_cursor(0) }}
  end,
  on_lines = function(_, _, _, first, last, new_last, bytecount)
    b2c_undo_on_lines[#b2c_undo_on_lines + 1] = {{ first, last, new_last, bytecount }}
  end,
}})
vim.cmd('2,4s/hit/longer/g')
b2c_undo_on_lines = {{}}
vim.cmd('undo')
local b2c_undo_cursor = api.nvim_win_get_cursor(0)

-- 3. Error & buffer state gates: nomodifiable, readonly, textlock, cmdwin, E486, /e
local b_nomod = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(b_nomod)
api.nvim_buf_set_lines(b_nomod, 0, -1, false, {{ 'foo foo', 'bar foo' }})
vim.bo[b_nomod].modifiable = false
local nomod_err = err_msg(function() vim.cmd('%s/foo/BAR/g') end)
local nomod_lines = api.nvim_buf_get_lines(b_nomod, 0, -1, false)

local b_ro = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(b_ro)
api.nvim_buf_set_lines(b_ro, 0, -1, false, {{ 'foo foo', 'bar foo' }})
vim.bo[b_ro].modified = false
vim.bo[b_ro].readonly = true
local ro_err = err_msg(function() vim.cmd('%s/foo/BAR/g') end)
local ro_lines = api.nvim_buf_get_lines(b_ro, 0, -1, false)
local ro_modified = vim.bo[b_ro].modified

-- 3b. FileChangedRO attaching on_lines listener mid-substitute (stale allow_chunked_undo regression)
local b_ro_attach = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(b_ro_attach)
local ro_attach_lines = {{}}
for i = 1, 30 do
  ro_attach_lines[i] = (i <= 12 or i == 25) and 'hit item' or 'plain'
end
api.nvim_buf_set_lines(b_ro_attach, 0, -1, false, ro_attach_lines)
vim.o.undolevels = vim.o.undolevels
vim.bo[b_ro_attach].modified = false
vim.bo[b_ro_attach].readonly = true
local ro_attach_undo_ev = {{}}
local ro_au = api.nvim_create_autocmd('FileChangedRO', {{
  buffer = b_ro_attach,
  once = true,
  callback = function()
    vim.bo[b_ro_attach].readonly = false
    api.nvim_buf_attach(b_ro_attach, false, {{
      on_lines = function(_, _, _, first, last, new_last, bytecount)
        ro_attach_undo_ev[#ro_attach_undo_ev + 1] = {{ first, last, new_last, bytecount }}
      end,
    }})
  end,
}})
vim.cmd('%s/hit/HIX/g')
pcall(api.nvim_del_autocmd, ro_au)
ro_attach_undo_ev = {{}}
vim.cmd('undo')
local ro_attach_undo_after = ro_attach_undo_ev

local b_tl = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(b_tl)
api.nvim_buf_set_lines(b_tl, 0, -1, false, {{ 'foo one', 'foo two' }})
_G._sub100k_tl_err = 'UNSET'
_G._sub100k_tl_probe = function()
  _G._sub100k_tl_err = err_msg(function() vim.cmd('%s/foo/BAR/g') end)
  return 'ok'
end
api.nvim_eval_statusline('%{{v:lua._sub100k_tl_probe()}}', {{}})
local textlock_err = _G._sub100k_tl_err
local textlock_lines = api.nvim_buf_get_lines(b_tl, 0, -1, false)

local b_cw = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(b_cw)
api.nvim_buf_set_lines(b_cw, 0, -1, false, {{ 'outer foo' }})
fn.histadd('cmd', 'echo "foo cmd1"')
fn.histadd('cmd', 'echo "foo cmd2"')
_G._sub100k_cw = {{}}
api.nvim_create_autocmd('CmdwinEnter', {{
  once = true,
  callback = function()
    _G._sub100k_cw.err = err_msg(function() vim.cmd('%s/foo/BAR/g') end)
    _G._sub100k_cw.lines = api.nvim_buf_get_lines(0, -3, -1, false)
    vim.cmd('q')
  end,
}})
api.nvim_feedkeys('q:', 'tx', false)
local cmdwin_res = _G._sub100k_cw
local cmdwin_outer_lines = api.nvim_buf_get_lines(b_cw, 0, -1, false)

-- 4. 'gdefault' toggling
local b_gd = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(b_gd)
api.nvim_buf_set_lines(b_gd, 0, -1, false, {{
  'foo foo foo',
  'foo foo foo',
  'foo foo foo',
}})
vim.o.gdefault = true
vim.cmd('1s/foo/ALL/')
vim.cmd('2s/foo/ONE/g')
vim.o.gdefault = false
vim.cmd('3s/foo/ONE/')
local gdefault_lines = api.nvim_buf_get_lines(b_gd, 0, -1, false)

-- 5. Count & range forms (:2,3s, :.,+1s, :'a,'bs, trailing count :2s/.../g 2, /n, /e)
local b_rng = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(b_rng)
api.nvim_buf_set_lines(b_rng, 0, -1, false, {{
  'L1 foo foo',
  'L2 foo foo',
  'L3 foo foo',
  'L4 foo foo',
  'L5 foo foo',
  'L6 foo foo',
}})
vim.cmd('2,3s/foo/R23/g')
api.nvim_win_set_cursor(0, {{ 4, 0 }})
vim.cmd('.,+1s/foo/R45/')
api.nvim_buf_set_mark(b_rng, 'a', 5, 0, {{}})
api.nvim_buf_set_mark(b_rng, 'b', 6, 0, {{}})
vim.cmd("'a,'bs/foo/RAB/g")
local range_after_marks = api.nvim_buf_get_lines(b_rng, 0, -1, false)

local b_cnt = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(b_cnt)
api.nvim_buf_set_lines(b_cnt, 0, -1, false, {{
  'C1 foo',
  'C2 foo',
  'C3 foo',
  'C4 foo',
}})
vim.cmd('2s/foo/CNT/g 2')
local count_form_lines = api.nvim_buf_get_lines(b_cnt, 0, -1, false)
local count_n_out = fn.execute('%s/foo/NOCHANGE/gn')
local count_n_lines = api.nvim_buf_get_lines(b_cnt, 0, -1, false)
local flag_e_err = err_msg(function() vim.cmd('%s/NoSuchLiteralXYZ/ok/ge') end)

-- 6. & and ~ in replacement, combining mark, /i, and E486 error
local b3 = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(b3)
api.nvim_buf_set_lines(b3, 0, -1, false, {{
  'ab ab ab',
  'a\\204\\129 a',
  'Ab AB ab',
  'foo bar baz',
  'foo bar baz',
  'foo bar baz',
}})
vim.cmd('1s/ab/XY/')
vim.cmd('2s/a/Z/g')
vim.cmd('3s/ab/[&]/gi')
vim.cmd('4s/foo/<&>/g')
vim.cmd('5s/foo/PREV/g')
vim.cmd('5s/bar/~/g')
vim.cmd('6s/foo/\\\\&\\\\~/g')
local b3_lines = api.nvim_buf_get_lines(b3, 0, -1, false)
local e486 = err_msg(function() vim.cmd('%s/NoSuchLiteralXYZ/ok/g') end)

local out = {{
  b1_after = b1_after,
  b1_marks = b1_marks,
  b1_extmarks = b1_extmarks,
  b1_undone = b1_undone,
  b1_redone = b1_redone,
  on_bytes_count = #on_bytes_ev,
  on_lines_count = #on_lines_ev,
  on_bytes_ev = on_bytes_ev,
  on_lines_ev = on_lines_ev,
  b2_sample = b2_sample,
  b2_marks = b2_marks,
  b2_undone_exact = b2_undone_exact,
  b2_redone_exact = b2_redone_exact,
  undo_on_lines_count = #undo_on_lines_after,
  undo_on_lines_after = undo_on_lines_after,
  on_bytes_cursors = on_bytes_cursors,
  b2c_undo_on_lines = b2c_undo_on_lines,
  b2c_undo_cursor = b2c_undo_cursor,
  b2d_end_mark = b2d_end_mark,
  b2d_undo_on_lines = b2d_undo_on_lines,
  nomod_err = nomod_err,
  nomod_lines = nomod_lines,
  ro_err = ro_err,
  ro_lines = ro_lines,
  ro_modified = ro_modified,
  ro_attach_undo_after = ro_attach_undo_after,
  textlock_err = textlock_err,
  textlock_lines = textlock_lines,
  cmdwin_res = cmdwin_res,
  cmdwin_outer_lines = cmdwin_outer_lines,
  gdefault_lines = gdefault_lines,
  range_after_marks = range_after_marks,
  count_form_lines = count_form_lines,
  count_n_out = count_n_out,
  count_n_lines = count_n_lines,
  flag_e_err = flag_e_err,
  b3_lines = b3_lines,
  e486 = e486,
}}
fn.writefile({{vim.json.encode(out)}}, {json.dumps(str(out_json))})
""",
        encoding="utf-8",
    )
    env = {k: v for k, v in os.environ.items() if k not in ("NVIM", "VIMRUNTIME")}
    env.update({
        "XDG_STATE_HOME": str(tmp / f"{tag}_state"),
        "XDG_DATA_HOME": str(tmp / f"{tag}_data"),
        "XDG_CACHE_HOME": str(tmp / f"{tag}_cache"),
        "TERM": "xterm-256color",
    })
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    proc = subprocess.run(
        [str(binary), "--headless", "--clean", "-i", "NONE", "-n", "-l", str(script)],
        env=env,
        capture_output=True,
        text=True,
        timeout=60,
    )
    assert proc.returncode == 0 and out_json.is_file(), (
        f"{tag} failed rc={proc.returncode} stderr={proc.stderr}"
    )
    return json.loads(out_json.read_text(encoding="utf-8"))


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="tier4-sub100k-") as td:
        tmp = Path(td)
        got = run_probe(binary, ROOT / "runtime", tmp, "rvi")
        assert got["b2_undone_exact"] is True, got
        assert got["b2_redone_exact"] is True, got
        assert got["b1_redone"] == got["b1_after"], got
        assert "E21" in got["nomod_err"], got["nomod_err"]
        assert "E565" in got["textlock_err"], got["textlock_err"]
        assert "E486" in got["e486"], got["e486"]
        assert got["flag_e_err"] == "OK", got["flag_e_err"]
        assert got["on_bytes_count"] > 0 and got["on_lines_count"] > 0, got
        assert got["undo_on_lines_count"] == 18, got["undo_on_lines_count"]
        if ORACLE.is_file():
            want = run_probe(ORACLE, None, tmp, "nvim")
            assert got == want, f"tier4_sub100k parity mismatch:\ngot={got}\nwant={want}"
    print(
        "PASS tier4_sub100k_parity (literal :%s nomodifiable/readonly/textlock/cmdwin/"
        "undo-redo/marks-extmarks/on_bytes-on_lines/gdefault/range-count/&~ == nvim 0.12.6)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
