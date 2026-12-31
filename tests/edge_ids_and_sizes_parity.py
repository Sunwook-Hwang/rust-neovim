#!/usr/bin/env python3
"""Ids, positions and sizes no caller should pass: the answer is nvim's, and no build aborts.

A debug build stops at a false assertion or an overflow that a release build passes over, so this
also holds for the build `make test` is run with. Covers highlight namespaces that were never
created, floats anchored past the last line, splits that do not fit the screen, positions at the ends
of the 32 and 64 bit integers, and swap files cut short.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

DRIVE = r"""
local a, o = vim.api, {}
local function t(name, f, ...)
  o[#o + 1] = name .. " " .. vim.inspect({ pcall(f, ...) }, { newline = "", indent = "" })
  pcall(vim.cmd, "redraw!")
end
local ns = a.nvim_create_namespace("x")
for _, id in ipairs { -1, -2, -2147483648, 0, 1, ns, ns + 1, 99999, 2147483647, 2147483648, 4294967296, 1e15 } do
  t("set " .. id, a.nvim_set_hl, id, "Edge", { fg = "#112233", bold = true })
  t("link " .. id, a.nvim_set_hl, id, "EdgeLink", { link = "Normal", default = true })
  t("empty " .. id, a.nvim_set_hl, id, "Edge", {})
  t("get " .. id, a.nvim_get_hl, id, { name = "Edge" })
  t("get id " .. id, a.nvim_get_hl, id, { id = -1 })
  t("use " .. id, a.nvim_set_hl_ns, id)
  t("used", a.nvim_get_hl_ns, {})
  t("use fast " .. id, a.nvim_set_hl_ns_fast, id)
  t("window " .. id, a.nvim_win_set_hl_ns, 0, id)
  t("window's", a.nvim_get_hl_ns, { winid = 0 })
  t("extmark " .. id, a.nvim_buf_set_extmark, 0, id, 0, 0, {})
  t("provider " .. id, a.nvim_set_decoration_provider, id, {})
  t("setcmdpos " .. id, vim.fn.setcmdpos, id)
  t("float " .. id, a.nvim_open_win, 0, false, { relative = "win", bufpos = { id, id }, row = 1, col = 1, width = 1, height = 1 })
  pcall(vim.cmd, "fclose!")
end
a.nvim_win_set_hl_ns(0, 0); a.nvim_set_hl_ns(0)
for _, size in ipairs { { 2, 12 }, { 3, 12 }, { 5, 13 }, { 9, 20 } } do
  for _, shown in ipairs { { 0, 0, "" }, { 2, 1, "" }, { 3, 2, "bar" }, { 1, 0, "bar" } } do
    vim.cmd("silent! only! | silent! set laststatus=0 winbar= cmdheight=1 showtabline=0")
    vim.cmd(("silent! set lines=%d columns=%d"):format(size[1], size[2]))
    vim.o.laststatus, vim.o.winbar = shown[1], shown[3]
    pcall(function() vim.o.cmdheight = shown[2] end)
    for step, c in ipairs { "split", "vsplit", "set wmh=0 wh=1", "split", "resize 99", "vsplit", "wincmd _", "split", "wincmd =", "set lines=2", "set lines=9" } do
      t(table.concat({ size[1], size[2], shown[1], shown[2], step, c }, " "), a.nvim_exec2, c, { output = true })
      o[#o + 1] = vim.inspect(vim.fn.winlayout(), { newline = "", indent = "" })
      for _, w in ipairs(a.nvim_tabpage_list_wins(0)) do
        o[#o + 1] = table.concat({ a.nvim_win_get_height(w), a.nvim_win_get_width(w) }, "x")
      end
    end
    vim.cmd("silent! set wmh& wh&")
  end
end
vim.cmd("silent! only! | silent! %d_ | call setline(1, ['hello', 'abc'])")
for _, n in ipairs { "-9223372036854775807-1", "-4294967296", "-4294967295", "-2147483649", "-2147483648", "-2147483647", "-1", "0", "1", "2147483647", "2147483648", "2147483649", "4294967296", "4294967297", "9223372036854775807" } do
  for _, call in ipairs {
    "setcmdline('abc', %s)", "setcmdpos(%s)", "screenpos(0, 1, %s)", "screenpos(0, %s, 1)", "screenattr(1, %s)", "screenchar(%s, 1)",
    "screenchars(1, %s)", "screenstring(%s, 1)", "synID(1, %s, 1)", "synstack(1, %s)", "synconcealed(1, %s)", "diff_hlID(1, %s)",
    "byte2line(%s)", "line2byte(%s)", "match('hello', 'l', %s)", "match('hello', 'l', 0, %s)", "match(['a', 'l', 'l'], 'l', 0, %s)",
    "matchstrpos('hello', 'l', 0, %s)", "matchend('hello', 'l', 0, %s)", "virtcol2col(0, 1, %s)", "byteidx('hello', %s)",
    "[settagstack(1, {'curidx': %s}), gettagstack(1).curidx]", "[setqflist([1, 2], 'r'), setqflist([], 'a', {'idx': %s}), getqflist({'idx': 0})]",
    "[setreg('a', 'x', 'b' .. (%s)), getregtype('a')]", "[setcursorcharpos(1, %s), getpos('.')]", "strgetchar('hello', %s)",
    "searchcount({'pattern': 'l', 'pos': [1, %s, 0], 'maxcount': 9})", "searchcount({'pattern': 'l', 'maxcount': %s})",
    "[setqflist([], ' ', {'nr': %s}), getqflist({'nr': %s}).nr]", "charidx('hello', %s)", "cursor(1, %s)", "col([1, %s])", "charcol([1, %s])",
    "virtcol([1, %s])", "virtcol([1, %s], 1)", "col([%s, 1])", "line([1, %s])", "[setpos('.', [0, 1, %s, 0]), getpos('.')]",
    "[setpos(\"'a\", [0, 1, %s, 0]), getpos(\"'a\"), col(\"'a\"), virtcol(\"'a\"), charcol(\"'a\")]",
    "[setpos('.', [0, 1, 1, %s]), getpos('.'), col('.'), virtcol('.')]", "[cursor([1, 1, %s]), getcurpos()]", "[cursor([1, 1, 0, %s]), getcurpos()]",
    "getregion([0, 1, %s, 0], [0, 1, 3, 0])", "getregionpos([0, 1, 1, 0], [0, 1, %s, 0])",
  } do
    t(call .. n, vim.fn.eval, (call:gsub("%%s", function() return "(" .. n .. ")" end)))
  end
end
vim.cmd("silent! %bwipe! | set lines=24 columns=80 swapfile updatecount=200 directory=" .. vim.g.dir)
vim.fn.writefile({ "x" }, vim.g.dir .. "/text"); vim.cmd("silent edit " .. vim.g.dir .. "/text"); vim.cmd("silent preserve")
local swap = vim.fn.readblob(vim.fn.swapname("%")); vim.cmd("bwipe!")
for _, size in ipairs { 0, 1, 170, 4095, 4097 } do
  vim.fn.writefile(swap, vim.g.dir .. "/cut.swp")
  vim.uv.fs_ftruncate(vim.uv.fs_open(vim.g.dir .. "/cut.swp", "r+", 420), size)
  t("recover " .. size, a.nvim_exec2, "silent recover " .. vim.g.dir .. "/cut.swp", { output = true })
end
vim.fn.writefile(vim.split(table.concat(o, "\n"), "\n"), vim.g.out); vim.cmd("qa!")
"""


def answers(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as directory:
        home = Path(directory).resolve()
        (home / "drive.lua").write_text(DRIVE)
        command = [str(binary), "--headless", "-n", "--clean", "--cmd", f"let g:out='{home}/out' | let g:dir='{home}'",
                   "-c", f"luafile {home}/drive.lua", "-c", "cquit"]
        run = subprocess.run(command, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
                             capture_output=True, timeout=90, check=False)
        assert run.returncode == 0, (binary, run.returncode, run.stderr[-600:])
        return (home / "out").read_text().replace(str(home), "").splitlines()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    want, got = answers(Path(pinned_nvim()).resolve()), answers(parser.parse_args().binary.resolve())
    if sys.platform == "linux":
        # nvim prints an int as a long: on x86 with the bits that did not fit. rvim says what nvim says on macOS.
        wide = "screenpos(0, %s, 1)-2147483649 "
        want = [wide + '{ false, "Vim:E966: Invalid line number: -2147483649" }' if line.startswith(wide) else line for line in want]
    different = [(w, g) for w, g in zip(want, got, strict=True) if w != g]
    assert not different, (len(different), different[:4])
    print(f"edge_ids_and_sizes_parity: {len(want)} answers as nvim")


if __name__ == "__main__":
    main()
