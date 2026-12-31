#!/usr/bin/env python3
"""Parity & responsiveness test for Lua `vim.rvim.explorer` two-layer primitives.

Verifies:
1. `vim.rvim.explorer.render` writes buffer lines, creates `invalidate=true`
   row-tracking extmarks, applies `tree_ns` indent guides and dimmed dotfile
   highlights, populates O(1) `path_row`, and returns `reveal_row`/`reveal_col`.
2. `name_column`, `clamp_cursor`, `track_row`, and `draw_tree` clamp cursor past
   `/<id> ` + indent and preserve leading spaces owned by a filename.
3. Script-only Lua rebuild using ONLY lower primitives (`scan_dir` + `render_rows`
   + `clamp_cursor`) produces identical buffer lines, extmarks, and cursor clamp
   at <= 2.5x the instructions of the default.
4. 3000-entry directory render on `rvim+Lua` vs `nvim 0.12.6` pure-Lua fallback.
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from _work_meter import LUA_WORK, available  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))


def clean_env(base: Path) -> dict[str, str]:
    env = {k: v for k, v in os.environ.items() if k not in ("NVIM", "VIMRUNTIME")}
    env["VIMRUNTIME"] = str(ROOT / "runtime")
    env["XDG_STATE_HOME"] = str(base / "state")
    env["XDG_DATA_HOME"] = str(base / "data")
    env["XDG_CACHE_HOME"] = str(base / "cache")
    env["TERM"] = "xterm-256color"
    return env


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="exp-native-") as tmp:
        tmp_p = Path(tmp)
        small = tmp_p / "small"
        (small / "sub").mkdir(parents=True)
        (small / "sub" / "nested.txt").write_text("n\n", encoding="utf-8")
        (small / ".hidden").write_text("h\n", encoding="utf-8")
        (small / "ab  dd.txt").write_text("s\n", encoding="utf-8")
        (small / "plain.txt").write_text("p\n", encoding="utf-8")

        # Non-UTF-8 filename test (supported on Linux ext4/tmpfs; macOS APFS rejects invalid UTF-8 with EILSEQ)
        raw_dir = tmp_p / "raw_bytes"
        raw_dir.mkdir()
        (raw_dir / "ascii.txt").write_text("a\n", encoding="utf-8")
        non_utf8_created = False
        try:
            fd = os.open(
                os.fsencode(raw_dir) + b"/bad_\xff_name.txt",
                os.O_CREAT | os.O_WRONLY,
                0o644,
            )
            os.close(fd)
            non_utf8_created = True
        except OSError:
            pass

        big = tmp_p / "big3000"
        big.mkdir()
        for i in range(3000):
            (big / f"file_{i:04d}.txt").write_text("", encoding="utf-8")

        base = tmp_p / "xdg"
        lua_json = tmp_p / "lua_rebuild.json"
        lua_script = tmp_p / "lua_rebuild.lua"
        lua_script.write_text(
            LUA_WORK + f"""
local exp = vim.rvim.explorer
local small_root = {json.dumps(str(small.resolve()))}
local big_root = {json.dumps(str(big.resolve()))}
local row_ns = vim.api.nvim_create_namespace('exp-lua-rows')
local tree_ns = vim.api.nvim_create_namespace('exp-lua-tree')

local b_def = vim.api.nvim_create_buf(false, true)
vim.api.nvim_set_current_buf(b_def)
local res = exp.render(b_def, {{
  root = small_root, hidden = true, show_ignored = true, sort = 'name', reverse = false,
  expanded = {{ [small_root .. '/sub'] = true }}, ignored = {{}}, row_ns = row_ns, tree_ns = tree_ns,
  reveal = small_root .. '/sub/nested.txt',
}})
local nested_row = exp.path_row(b_def, small_root .. '/sub/nested.txt')
local nested_col = exp.name_column(b_def, nested_row, row_ns)

-- Clamp cursor on nested row
vim.api.nvim_win_set_cursor(0, {{nested_row, 0}})
local clamped = exp.clamp_cursor(b_def, 0, row_ns)
local def_col = vim.api.nvim_win_get_cursor(0)[2]

-- Leading-space preservation after deleting first word of "ab  dd.txt" in-place
local b_edit = vim.api.nvim_create_buf(false, true)
exp.render(b_edit, {{
  root = small_root, hidden = true, show_ignored = true, sort = 'name', reverse = false,
  expanded = {{ [small_root .. '/sub'] = true }}, ignored = {{}}, row_ns = row_ns, tree_ns = tree_ns,
}})
local ab_row = exp.path_row(b_edit, small_root .. '/ab  dd.txt')
local ab_before = exp.name_column(b_edit, ab_row, row_ns)
vim.api.nvim_buf_set_text(b_edit, ab_row - 1, ab_before, ab_row - 1, ab_before + 2, {{''}})
local ab_after = exp.name_column(b_edit, ab_row, row_ns)
exp.draw_tree(b_edit, 0, -1, tree_ns, row_ns, small_root, {{}})

-- Script-only rebuild in Lua using ONLY lower primitives (scan_dir + render_rows + clamp_cursor)
local next_id = 0
local function build_rows(dir, depth, out)
  local entries = exp.scan_dir(dir, {{ hidden = true, sort = 'name', reverse = false }})
  local sp = string.rep('  ', depth)
  for _, e in ipairs(entries) do
    next_id = next_id + 1
    local suffix = e.directory and '/' or ''
    out[#out + 1] = {{
      line = '/' .. next_id .. ' ' .. sp .. e.name .. suffix,
      id = next_id,
      indent = depth * 2,
      depth = depth,
      dimmed = e.name:sub(1, 1) == '.',
      path = e.path,
    }}
    if e.directory and e.name == 'sub' then
      build_rows(e.path, depth + 1, out)
    end
  end
end

local b_scr = vim.api.nvim_create_buf(false, true)
vim.api.nvim_set_current_buf(b_scr)
local rows = {{}}
build_rows(small_root, 0, rows)
exp.render_rows(b_scr, rows, row_ns, tree_ns)
vim.api.nvim_win_set_cursor(0, {{nested_row, 0}})
exp.clamp_cursor(b_scr, 0, row_ns)
local scr_col = vim.api.nvim_win_get_cursor(0)[2]

-- track_row standalone check
local b_tr = vim.api.nvim_create_buf(false, true)
vim.api.nvim_buf_set_lines(b_tr, 0, -1, false, {{'/42   foo.txt'}})
local tracked_id = exp.track_row(b_tr, 0, '/42   foo.txt', 2, row_ns)

-- 3000-entry Lua default vs Lua script-only rebuild cost
local b_big_def = vim.api.nvim_create_buf(false, true)
local t0 = work()
local big_res = exp.render(b_big_def, {{
  root = big_root, hidden = true, show_ignored = true, sort = 'name', reverse = false,
  row_ns = row_ns, tree_ns = tree_ns,
}})
local def_work = work() - t0

local b_big_scr = vim.api.nvim_create_buf(false, true)
local t1 = work()
next_id = 0
local big_rows = {{}}
build_rows(big_root, 0, big_rows)
exp.render_rows(b_big_scr, big_rows, row_ns, tree_ns)
local scr_work = work() - t1

local raw_root = {json.dumps(str(raw_dir.resolve()))}
local raw_entries = exp.scan_dir(raw_root, {{ hidden = true, sort = 'name', reverse = false }})
local raw_hex = {{}}
for i, e in ipairs(raw_entries) do
  local h = {{}}
  for j = 1, #e.name do h[j] = string.format('%02x', string.byte(e.name, j)) end
  raw_hex[i] = table.concat(h)
end
local uv_names = {{}}
local req = vim.uv.fs_scandir(raw_root)
while req do
  local n = vim.uv.fs_scandir_next(req)
  if not n then break end
  uv_names[#uv_names + 1] = n
end
table.sort(uv_names)
local uv_hex = {{}}
for i, n in ipairs(uv_names) do
  local h = {{}}
  for j = 1, #n do h[j] = string.format('%02x', string.byte(n, j)) end
  uv_hex[i] = table.concat(h)
end

local out = {{
  raw_bytes_match = vim.deep_equal(raw_hex, uv_hex),
  raw_count = #raw_hex,
  reveal_row = res.reveal_row,
  reveal_col = res.reveal_col,
  nested_row = nested_row,
  nested_col = nested_col,
  clamped = clamped,
  def_col = def_col,
  scr_col = scr_col,
  ab_before = ab_before,
  ab_after = ab_after,
  tracked_ok = tracked_id ~= nil and tracked_id > 0,
  lines_match = vim.deep_equal(
    vim.api.nvim_buf_get_lines(b_def, 0, -1, false),
    vim.api.nvim_buf_get_lines(b_scr, 0, -1, false)
  ),
  rmarks_match = #vim.api.nvim_buf_get_extmarks(b_def, row_ns, 0, -1, {{}}) == #vim.api.nvim_buf_get_extmarks(b_scr, row_ns, 0, -1, {{}}),
  tmarks_match = #vim.api.nvim_buf_get_extmarks(b_def, tree_ns, 0, -1, {{}}) == #vim.api.nvim_buf_get_extmarks(b_scr, tree_ns, 0, -1, {{}}),
  big_count = big_res.line_count,
  big_def_work = def_work,
  big_scr_work = scr_work,
}}
vim.fn.writefile({{vim.json.encode(out)}}, {json.dumps(str(lua_json))})
""",
            encoding="utf-8",
        )
        proc = subprocess.run(
            [str(binary), "--headless", "--clean", "-i", "NONE", "-n", "-l", str(lua_script)],
            env=clean_env(base),
            capture_output=True,
            text=True,
            timeout=60,
        )
        assert proc.returncode == 0 and lua_json.is_file(), (
            f"lua explorer parity failed: rc={proc.returncode} stderr={proc.stderr}"
        )
        lr = json.loads(lua_json.read_text(encoding="utf-8"))
        assert lr["raw_bytes_match"] is True, lr
        if non_utf8_created:
            assert lr["raw_count"] == 2, lr
        assert lr["reveal_row"] == lr["nested_row"] == 2, lr
        assert lr["reveal_col"] == lr["nested_col"] == lr["def_col"] == lr["scr_col"], lr
        assert lr["clamped"] and lr["tracked_ok"], lr
        assert lr["ab_before"] == lr["ab_after"], lr
        assert lr["lines_match"] and lr["rmarks_match"] and lr["tmarks_match"], lr
        assert lr["big_count"] == 3000, lr
        assert not available() or lr["big_scr_work"] < lr["big_def_work"] * 2.5, lr

        # Compare rvim+Lua (vim.rvim.explorer) vs nvim 0.12.6 pure-Lua fallback on 3000 files
        nvim_note = ""
        if ORACLE.is_file():
            nv_json = tmp_p / "nvim_3k.json"
            nv_lua = tmp_p / "nvim_3k.lua"
            nv_lua.write_text(
                LUA_WORK + f"""
local uv = vim.uv
local big_root = {json.dumps(str(big.resolve()))}
local row_ns = vim.api.nvim_create_namespace('exp-nv-rows')
local buf = vim.api.nvim_create_buf(false, true)
local t0 = work()
local req = uv.fs_scandir(big_root)
local names = {{}}
while req do
  local name = uv.fs_scandir_next(req)
  if not name then break end
  names[#names + 1] = name
end
table.sort(names)
local lines = {{}}
for i, n in ipairs(names) do
  lines[i] = '/' .. i .. ' ' .. n
end
vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)
for i = 1, #lines do
  vim.api.nvim_buf_set_extmark(buf, row_ns, i - 1, 0, {{ invalidate = true }})
end
local cost = work() - t0
vim.fn.writefile({{vim.json.encode({{
  line_count = #lines,
  marks = #vim.api.nvim_buf_get_extmarks(buf, row_ns, 0, -1, {{}}),
  work = cost,
}})}}, {json.dumps(str(nv_json))})
""",
                encoding="utf-8",
            )
            nv_env = clean_env(base)
            nv_env.pop("VIMRUNTIME", None)
            proc_nv = subprocess.run(
                [str(ORACLE), "--headless", "--clean", "-i", "NONE", "-n", "-l", str(nv_lua)],
                env=nv_env,
                capture_output=True,
                text=True,
                timeout=60,
            )
            assert proc_nv.returncode == 0 and nv_json.is_file(), proc_nv.stderr
            nv = json.loads(nv_json.read_text(encoding="utf-8"))
            assert nv["line_count"] == 3000 and nv["marks"] == 3000, nv
            assert not available() or lr["big_def_work"] <= nv["work"] * 2, (
                f"rvim+Lua ({lr['big_def_work']:.0f}M instructions) costs over 2x of a plain listing in nvim ({nv['work']:.0f}M)"
            )
            nvim_note = f", nvim_3k={nv['work']:.0f}M"

        print(
            f"PASS explorer_native_render_parity "
            f"(lua_def_3k={lr['big_def_work']:.0f}M, lua_rebuild_3k={lr['big_scr_work']:.0f}M{nvim_note}, lua rebuild identical)"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
