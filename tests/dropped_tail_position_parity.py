#!/usr/bin/env python3
"""A position in or behind bytes that a conversion dropped reads what nvim 0.12.6 reads there (#911).

`:edit ++bad=drop` can leave a last line with bytes behind a NUL. The text ends at the NUL, but positions reach up to
the stored length: the end of getregionpos() with `exclusive`, of vim.hl.range() and of the underline of a diagnostic,
the cursor with 'virtualedit', the '> mark. nvim reads from such a position up to the next NUL. rvim read only the
text, so the end was one column off, and `x`, CTRL-A, `P` and others changed another text than in nvim.

REGIONS asks for every region of a line, SELECT yanks, deletes and puts over its end, KEYS types every kind of key at a
position behind the text. SELECT and KEYS run one row of --parts; `--parts 1` runs all of them.

usage: dropped_tail_position_parity.py [--part <n>] [--parts <n>] <binary>
"""

import argparse
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import subprocess

from _editor_env import editor_env, oracle_path

LUA = r"""
local out, fn, api = {}, vim.fn, vim.api
local part, parts, nth = tonumber(vim.env.PART), tonumber(vim.env.PARTS), 0
vim.cmd('set nofsync noswapfile')
local function show(v) return (fn.strtrans(vim.inspect(v)):gsub('ns_id = %d+', ''):gsub('%s+', ' ')) end
local function row(...) out[#out + 1] = show({ ... }) end
local function open(text)
  local file = assert(io.open('in', 'wb')) file:write(text) file:close()
  vim.o.virtualedit, vim.o.selection = '', 'inclusive'
  vim.cmd('silent edit! ++enc=utf-8 ++bad=drop in')
end
local function mine() nth = nth + 1 return nth % parts == part end
local function press(keys, ...)
  local ok, err = pcall(vim.cmd, 'silent normal! ' .. keys)
  vim.cmd('normal! \27')
  local starts, marks = {}, {}
  for i = 1, fn.line('$') + 1 do starts[i] = fn.line2byte(i) end
  for _, mark in ipairs({ "'<", "'>", "'[", "']", '.' }) do marks[#marks + 1] = fn.getpos(mark) end
  row({ ... }, keys, ok or err:match('E%d+.*') or err, fn.getreg('"', 1, 1), fn.getregtype('"'), fn.getline(1, '$'), starts, marks,
    fn.virtcol('.'))
end

for _, text in ipairs({ 'line0\nalpha\xed\x95', 'line0\nalpha\xe2\x82', 'line0\nalpha\xc3', 'line0\nalph\xc3\xa9\xf0\x9f\x98', 'line0\n\xed\x95' }) do
  open(text)
  local ns, last = api.nvim_create_namespace('x'), fn.col({ 2, '$' })
  for _, col in ipairs({ last - 1, last, 99 }) do
    api.nvim_buf_clear_namespace(0, ns, 0, -1)
    vim.hl.range(0, ns, 'Search', { 1, 0 }, { 1, col })
    vim.hl.range(0, ns, 'Search', { 1, 0 }, { 1, col }, { inclusive = true })
    row('range', text, col, api.nvim_buf_get_extmarks(0, ns, 0, -1, { details = true }))
    vim.diagnostic.set(ns, 0, { { lnum = 1, col = 0, end_col = col, severity = 4, message = 'h' } })
    for name, under in vim.spairs(api.nvim_get_namespaces()) do
      if name:find('underline') then
        row('diagnostic', text, col, api.nvim_buf_get_extmarks(0, under, 0, -1, { details = true }))
      end
    end
    vim.diagnostic.reset(ns, 0)
  end
  for _, exclusive in ipairs({ true, false }) do for _, eol in ipairs({ true, false }) do
    for _, type in ipairs({ 'v', 'V', '\22' }) do for _, ve in ipairs({ '', 'all' }) do
      vim.o.virtualedit = ve
      for from = 1, last do for to = from, last do
        local opts = { exclusive = exclusive, eol = eol, type = type }
        local at = { { 0, 2, from, 0 }, { 0, 2, to, 0 } }
        row(text, ve, opts, from, to, fn.getregionpos(at[1], at[2], opts), fn.getregion(at[1], at[2], { exclusive = exclusive, type = type }))
      end end
    end end
  end end
end

-- without `yygvp`: there nvim reads behind the line that it has just put
local SELECT = {
  'ggvGy', 'ggvG$y', 'ggv/below\ry', 'ggVGy', 'gg\22G$y', 'ggwvG$y', '2G$vy', '2G0vg_y', '2G0y$', '2G0v$y',
  '2G0y/below\r', '2G$y0', '2G0v$d', 'ggvG$d', '2G0v$c+\27', '2G0v$~', '2G0v$rx', '2G0v$gU', '2G0\22$y',
  '2G0v$"aygv"byP', 'ggvG$yGp', 'ggvG$yGP', 
}
for _, text in ipairs({ 'line0\nalpha\xed\x95', 'line0\nal\xc3\xa9\xf0\x9f\x98', 'line0\n\xe2\x82', 'li\nabcdefgh\xe2' }) do
  for _, ve in ipairs({ '', 'all' }) do for _, selection in ipairs({ 'inclusive', 'exclusive' }) do
    for _, below in ipairs({ false, true }) do for _, keys in ipairs(SELECT) do if mine() then
      open(text)
      fn.setreg('"', '') fn.setreg('a', '')
      if below then fn.append(2, 'below') end
      vim.o.virtualedit, vim.o.selection = ve, selection
      press(keys, text, ve, selection, below)
    end end end
  end end
end

local KEYS = {
  '"rp', '"rP', '"rgp', '"lp', '"lgP', 'v"lp', 'v"rp', 'v"lP', ':let @"=expand("<cword>")."|".expand("<cWORD>")."|".expand("<cexpr>")\r',
  'x', 'X', 'p', 'P', 'gp', 'gP', 'a!\27', 'i!\27', 'A!\27', 'R!\27', 'r!', 'r\r', '~', 'g~l', 'gUl', 'd0', 'dh',
  'dl', 'db', 'dw', 'de', 'dd', 'D', 'C!\27', 's!\27', 'cw!\27', 'y0', 'yl', 'yw', 'yiw', 'viwy', 'vy', 'vp',
  'vhy', 'vly', 'v0y', 'v$y', 'v$hy', 'vG$y', '\22kly', '\22kld', '\22k$A!\27', '\22kI!\27', 'vd', 'vx', 'v~',
  'vr!', 'vu', 'h', 'l', '0', '$', 'g_', 'b', 'e', 'w', 'ge', 'gE', 'B', 'j', 'k', '%', '*', '#', 'ga', 'g8',
  'J', 'gJ', 'kJ', 'kgJ', 'o!\27', 'O!\27', 'I!\27', 'gi!\27', 'i\23\27', 'i\21\27', 'i\8\27', 'a\8\27',
  'i\r\27', 'a\r\27', 'i\15x\27', 'i\11\27', 'i\5\27', 'i\25\27', 'i\24\14\27', '<<', '>>', '==', 'gqq', 'gww',
  '\1', '\24', '.', 'xu', 'x.', 'ma`a', 'vaw\27', 'vab\27', '(', ')', '{', '}', 'q/\r', 'n', '/2\r', '?2\r',
  '/$\r', 'gn\27', 'gv\27', 'gvy', 'g&', '&', 'zf0', 'zo', 'm[', 'm]', 'g??', '!!cat\r', '"ayl"aP', '3p', 'y3l',
  'ylp', 'dlp', 'dawP', 'gJx', 'R\8\27', 'Ra\8\27', 'gR!\27', 'gRa\8\27', 'a\15$!\27', 'i\15l!\27',
  'a\22u00e9\27', 'a\11e:\27', 'g\1', 'g0', 'g$', 'gm', 'gM', '|', '9|', '10gg', 'gI!\27', 'zh', 'zl', 'ze',
}
for _, text in ipairs({ 'x12\nalpha 2\xed\x95', 'x12\n\xe2\x82\xac 2\xf0\x9f\x98' }) do
  for _, selection in ipairs({ 'inclusive', 'exclusive' }) do for _, ve in ipairs({ '', 'onemore', 'all' }) do
    for _, col in ipairs({ 1, 6, 7, 8, 9, 10, 11, 12 }) do for _, keys in ipairs(KEYS) do if mine() then
      open(text)
      fn.setreg('"', 'RR') fn.setreg('a', '') fn.setreg('/', '2') fn.setreg('r', 'zz\ny', 'v')
      fn.setreg('l', 'zz', 'V')
      vim.o.virtualedit, vim.o.selection = ve, selection
      fn.cursor(2, col)
      press(keys, text, ve, selection, col, fn.getpos('.'))
    end end end
  end end
end
fn.writefile(out, vim.env.OUT)
vim.cmd('qa!')
"""


def rows(binary: str, script: Path, home: Path, args: argparse.Namespace) -> list[str]:
    home.mkdir()
    env = editor_env(home, binary) | {"OUT": str(home / "out"), "PART": str(args.part), "PARTS": str(args.parts)}
    command = [binary, "--clean", "--headless", "-n", "-i", "NONE", "-S", str(script)]
    subprocess.run(command, cwd=home, env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=600)
    out = home / "out"
    return out.read_text(errors="replace").splitlines() if out.exists() else ["no rows"]


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=lambda path: str(Path(path).resolve()))  # it runs in another folder
    parser.add_argument("--part", type=int, default=0)
    parser.add_argument("--parts", type=int, default=7)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory).resolve()
        script = root / "script.lua"
        script.write_text(LUA)
        with ThreadPoolExecutor(2) as pool:
            got = pool.submit(rows, args.binary, script, root / "rvim", args)
            want = pool.submit(rows, str(oracle_path()), script, root / "nvim", args)
            got, want = got.result(), want.result()
    wrong = [pair for pair in zip(got, want) if pair[0] != pair[1]]
    for mine, theirs in wrong[:20]:
        print(f"rvim: {mine}\nnvim: {theirs}\n")
    print(f"{len(want)} rows, {len(wrong)} differ")
    return int(bool(wrong) or len(got) != len(want) or len(want) < 1000)


if __name__ == "__main__":
    sys.exit(main())
