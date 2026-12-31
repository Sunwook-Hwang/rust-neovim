#!/usr/bin/env python3
"""Wave 6 memline in-place replace & undo_apply edge-case parity vs pinned nvim 0.12.6.

Verifies:
1. line2byte() consistency after line length increase/decrease in-place replace (stale byte_offset guard).
2. Bulk delete of all lines + undo/redo (empty 1-line sentinel preservation).
3. nvim_buf_attach on_bytes callback parity across in-place replace, multi-line undo/redo, and bulk delete.
4. An edited line that is not in its block yet keeps its text whatever reads, edits, splits or moves other lines.
5. The first window has its cursor in line 0 until it is used: text that nvim_put() puts there is given up.
"""
import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

ROOT = Path(__file__).resolve().parent.parent
ORACLE = pinned_nvim()

LUA_PROBE = r"""
local api = vim.api
local fn = vim.fn
local out = {}

-- First of all: only now the cursor of the first window is in line 0.
do
  local steps = {}
  for i = 1, 3 do
    api.nvim_put({ "x" }, "c", true, true)
    steps[i] = { api.nvim_buf_get_lines(0, 0, -1, false), fn.line2byte(1), fn.line2byte(2) }
  end
  api.nvim_buf_set_lines(0, 0, -1, false, { "one", "two" })
  steps[4] = { api.nvim_buf_get_lines(0, 0, -1, false), fn.line2byte(1), fn.line2byte(3) }
  out.line_zero = steps
end

-- 1. line2byte() consistency across growing/shrinking/same-len in-place replace
do
  vim.cmd("enew!")
  local b = api.nvim_get_current_buf()
  api.nvim_buf_set_lines(b, 0, -1, false, {
    "alpha",
    "beta_mid",
    "gamma_tail",
    "delta_end",
  })
  local before = { fn.line2byte(1), fn.line2byte(2), fn.line2byte(3), fn.line2byte(4), fn.line2byte(5) }
  -- Prime cached line 2 and its byte_offset
  local _ = fn.line2byte(2)
  -- Grow line 2 in-place
  api.nvim_buf_set_lines(b, 1, 2, false, { "beta_mid_much_longer_replacement_text" })
  local after_grow = { fn.line2byte(1), fn.line2byte(2), fn.line2byte(3), fn.line2byte(4), fn.line2byte(5) }
  -- Shrink line 2 in-place
  api.nvim_buf_set_lines(b, 1, 2, false, { "b" })
  local after_shrink = { fn.line2byte(1), fn.line2byte(2), fn.line2byte(3), fn.line2byte(4), fn.line2byte(5) }
  -- Grow line 1 in-place and re-query line 2 immediately
  local _ = fn.line2byte(1)
  api.nvim_buf_set_lines(b, 0, 1, false, { "alpha_expanded_0123456789" })
  local after_l1 = { fn.line2byte(1), fn.line2byte(2), fn.line2byte(3), fn.line2byte(4), fn.line2byte(5) }
  out.line2byte = {
    before = before,
    after_grow = after_grow,
    after_shrink = after_shrink,
    after_l1 = after_l1,
    lines = api.nvim_buf_get_lines(b, 0, -1, false),
  }
end

-- 2. Bulk delete ALL lines + undo + redo (empty 1-line sentinel)
do
  vim.cmd("enew!")
  local b = api.nvim_get_current_buf()
  local init = {}
  for i = 1, 64 do
    init[i] = string.format("row_%03d_payload", i)
  end
  api.nvim_buf_set_lines(b, 0, -1, false, init)
  vim.o.undolevels = vim.o.undolevels
  vim.cmd("silent %d")
  local after_del = {
    count = api.nvim_buf_line_count(b),
    lines = api.nvim_buf_get_lines(b, 0, -1, false),
    l2b1 = fn.line2byte(1),
    l2b2 = fn.line2byte(2),
  }
  vim.cmd("silent undo")
  local after_undo = {
    count = api.nvim_buf_line_count(b),
    first = api.nvim_buf_get_lines(b, 0, 2, false),
    last = api.nvim_buf_get_lines(b, 62, 64, false),
    l2b64 = fn.line2byte(64),
  }
  vim.cmd("silent redo")
  local after_redo = {
    count = api.nvim_buf_line_count(b),
    lines = api.nvim_buf_get_lines(b, 0, -1, false),
  }
  out.delete_all_undo = {
    after_del = after_del,
    after_undo = after_undo,
    after_redo = after_redo,
  }
end

-- 3. nvim_buf_attach on_bytes parity across replace, same-count undo/redo, bulk delete undo/redo
do
  vim.cmd("enew!")
  local b = api.nvim_get_current_buf()
  api.nvim_buf_set_lines(b, 0, -1, false, {
    "one_ascii",
    "two_한글_utf8",
    "three_line",
    "four_line",
    "five_line",
    "six_line",
  })
  local events = {}
  api.nvim_buf_attach(b, false, {
    on_bytes = function(_, _, _, sr, sc, sb, old_er, old_ec, old_eb, new_er, new_ec, new_eb)
      events[#events + 1] = { sr, sc, sb, old_er, old_ec, old_eb, new_er, new_ec, new_eb }
    end,
  })
  vim.o.undolevels = vim.o.undolevels
  -- Same-count multi-line replace (exercises in-place replace + undo_apply same-count path)
  api.nvim_buf_set_lines(b, 1, 4, false, {
    "TWO_REPLACED_한글_LONGER",
    "THREE_SHORT",
    "FOUR_SAME",
  })
  vim.cmd("silent undo")
  vim.cmd("silent redo")
  vim.o.undolevels = vim.o.undolevels
  -- Bulk delete of 4 lines + undo
  api.nvim_buf_set_lines(b, 1, 5, false, {})
  vim.cmd("silent undo")
  out.on_bytes = {
    events = events,
    final_lines = api.nvim_buf_get_lines(b, 0, -1, false),
    final_l2b = { fn.line2byte(1), fn.line2byte(2), fn.line2byte(3), fn.line2byte(6), fn.line2byte(7) },
  }
end

-- 4. 1-line empty buffer setline(1, 1000 lines) ml_chunksize / line2byte / byte2line / :go
do
  vim.cmd("enew!")
  local lines = {}
  for i = 1, 1000 do
    lines[i] = string.format("LINE_%05d_%s", i, string.rep("abcdefghij", 6))
  end
  fn.setline(1, lines)
  local l2b = {
    fn.line2byte(1),
    fn.line2byte(2),
    fn.line2byte(401),
    fn.line2byte(1000),
    fn.line2byte(1001),
  }
  local b2l = {
    fn.byte2line(1),
    fn.byte2line(72),
    fn.byte2line(73),
    fn.byte2line(28801),
    fn.byte2line(71999),
    fn.byte2line(72000),
  }
  vim.cmd("goto 28805")
  local pos_mid = api.nvim_win_get_cursor(0)
  vim.cmd("goto 71999")
  local pos_end = api.nvim_win_get_cursor(0)
  out.single_line_setline_1000 = {
    l2b = l2b,
    b2l = b2l,
    pos_mid = pos_mid,
    pos_end = pos_end,
  }
end

-- 5. An edited line is only in the line cache until it is flushed: whatever reads, edits or moves
-- other lines meanwhile, its text stays.
do
  local function state(b)
    local lines = api.nvim_buf_get_lines(b, 0, -1, false)
    return { #lines, fn.sha256(table.concat(lines, "\n")), fn.line2byte(#lines + 1), fn.line2byte(#lines - 3) }
  end
  local function fill(count, width)
    vim.cmd("enew!")
    local lines = {}
    for i = 1, count do
      lines[i] = string.format("%05d x %s", i, string.rep("y", i % width))
    end
    api.nvim_buf_set_lines(0, 0, -1, false, lines)
    vim.o.undolevels = vim.o.undolevels
    return api.nvim_get_current_buf()
  end
  local steps = {}
  local function step(name, b)
    steps[#steps + 1] = { name, state(b) }
  end

  local b = fill(600, 90)
  -- A line that is edited many times, with a read of a far line between two edits.
  for i = 1, 40 do
    vim.cmd("normal! 300GAz" .. i)
    fn.getline((i * 37) % 600 + 1)
    vim.cmd("normal! 0x")
  end
  step("edit and read", b)
  -- The edited line does not fit in its block any more: the flush splits the block.
  vim.cmd("normal! 301G3000Aq")
  fn.getline(1)
  vim.cmd("normal! 301GrQ")
  vim.cmd("normal! 302G5000Iw")
  step("split by the flush", b)
  -- The marks of :global stay on their lines when a marked line moves to another block.
  vim.cmd([[silent g/x/s/$/\=repeat("k", line(".") % 7 * 60)/]])
  step("global grows", b)
  vim.cmd([[silent g/^00\d*5 /s/k//g | -1join]])
  step("global shrinks and joins", b)
  vim.cmd([[silent %s/y\+/\=len(getline(line(".") % 50 + 1)) . submatch(0)[0:3]/ge]])
  step("substitute reads other lines", b)
  vim.cmd([[silent %s/ /\r/e]])
  step("substitute breaks lines", b)
  vim.cmd("silent sort!")
  step("sort", b)
  vim.bo.textwidth = 40
  vim.cmd("silent normal! 100GgqG")
  step("format", b)
  vim.cmd([[silent 1,200s/^/\t/ | set tabstop=3 expandtab | silent retab]])
  step("retab", b)
  vim.cmd("silent 10,90move 300 | silent 5,20copy $")
  step("move and copy", b)
  for i = 1, 8 do
    vim.cmd("silent undo")
    step("undo " .. i, b)
  end
  for i = 1, 8 do
    vim.cmd("silent redo")
    step("redo " .. i, b)
  end

  -- A listener reads the lines while one of them is edited.
  b = fill(300, 50)
  local seen = {}
  api.nvim_buf_attach(b, false, {
    on_lines = function(_, _, _, first, last, new_last, bytes)
      local near = api.nvim_buf_get_lines(b, first, new_last, false)
      local far = api.nvim_buf_get_lines(b, 250, 251, false)
      seen[#seen + 1] = { first, last, new_last, bytes, near, far }
    end,
  })
  vim.cmd("normal! 120GAone")
  vim.cmd("normal! 0xxiab")
  vim.cmd("normal! 121GyyP")
  vim.cmd("normal! 120GJ")
  vim.cmd("normal! ddu")
  fn.setline(251, "far")
  vim.cmd([[silent 118,122s/x/\=getline(251)/]])
  step("listener", b)

  -- The empty line of a buffer without lines was edited, and the buffer is filled again.
  fn.setline(1, "gone soon")
  vim.cmd("silent %d")
  api.nvim_buf_set_lines(b, 0, 1, false, { "" })
  api.nvim_buf_set_text(b, 0, 0, 0, 0, { "a", "b" })
  vim.cmd("silent %d")
  local file = fn.tempname()
  fn.writefile({ "r1", "r2", "r3" }, file)
  vim.cmd("silent 0read " .. file)
  step("read into an emptied buffer", b)
  vim.cmd("silent %d")
  vim.cmd("silent edit! " .. file)
  step("edit after emptying", api.nvim_get_current_buf())
  fn.setline(1, "")
  vim.cmd("silent edit!")
  step("edit again", api.nvim_get_current_buf())
  fn.delete(file)
  out.edited_line = { steps = steps, seen = seen }
end

print("PROBE=" .. vim.json.encode(out))
"""


def run_probe(binary: Path, runtime: Path | None) -> dict:
    with tempfile.TemporaryDirectory(prefix="wave6-ml-") as td:
        script = Path(td) / "probe.lua"
        script.write_text(LUA_PROBE)
        env = editor_env(binary)
        env.pop("NVIM", None)
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        p = subprocess.run(
            [str(binary), "--clean", "--headless", "-n", "-c", f"luafile {script}", "-c", "qa!"],
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            timeout=60,
        )
        assert p.returncode == 0, f"{binary} failed rc={p.returncode}: {p.stderr}"
        for line in (p.stdout + "\n" + p.stderr).splitlines():
            if line.startswith("PROBE="):
                return json.loads(line[len("PROBE="):])
        raise AssertionError(f"missing PROBE= in output of {binary}: stdout={p.stdout!r} stderr={p.stderr!r}")


def main() -> int:
    rvi = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    runtime = ROOT / "runtime"
    assert ORACLE.is_file(), f"missing pinned nvim 0.12.6 at {ORACLE}"
    want = run_probe(ORACLE, None)
    got = run_probe(rvi, runtime)
    for key in ("line_zero", "line2byte", "delete_all_undo", "on_bytes", "single_line_setline_1000", "edited_line"):
        assert got[key] == want[key], f"wave6 memline/undo parity mismatch in {key}:\ngot={json.dumps(got[key])}\nwant={json.dumps(want[key])}"
    print("PASS wave6_memline_undo_parity (line_zero + line2byte + delete_all_undo + on_bytes + single_line_setline_1000 + edited_line exact match with nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
