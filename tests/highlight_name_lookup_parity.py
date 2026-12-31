#!/usr/bin/env python3
"""Highlight groups and colours are found by name as in nvim 0.12.6.

The names include an empty one, one with a NUL, one that is too long and one with invalid
characters. They go through the API, :highlight, :syntax, signs, matches and the colours of a
:terminal.

Usage: highlight_name_lookup_parity.py [rvi-binary]
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, runtime_for

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))
PROBE = r"""
local out = {}
local function note(what, ...) out[#out + 1] = { what, ... } end
local function try(what, f, ...) note(what, pcall(f, ...)) end
local api = vim.api
local colours = { 'Red', 'red', 'RED\0x', '', '\0', '#12aBcD', '#12345', '#1234567', '#12345g', 'fg', 'BG',
  'background', 'Foreground', 'NONE', 'none', 'NvimLightBlue', 'nosuch', ' red', ('x'):rep(300) }
for _, normal in ipairs({ 'guifg=NONE guibg=NONE', 'guifg=#010203 guibg=#040506' }) do
  vim.cmd('highlight Normal ' .. normal)
  for i, name in ipairs(colours) do
    try('colour', api.nvim_get_color_by_name, name)
    try('set', api.nvim_set_hl, 0, 'Try' .. i, { fg = name, bg = name, sp = name })
    note('get', api.nvim_get_hl(0, { name = 'Try' .. i }))
    note('messages', vim.fn.execute('silent! highlight Try' .. i))
  end
end
local first = api.nvim_get_hl_id_by_name('FirstNew')
local names = { 'Comment', 'comment', 'New.Group', 'New.Group.sub', '@a.b.c', '', 'a b', 'a\0b', 'a-b', 'é',
  ('n'):rep(200), ('n'):rep(201) }
for _, name in ipairs(names) do
  local ok, id = pcall(api.nvim_get_hl_id_by_name, name)
  note('id', ok, type(id) == 'number' and id - first or id)
  try('hl', function() return api.nvim_get_hl(0, { name = name, create = false }) end)
  try('set', api.nvim_set_hl, 0, name, { bold = true })
  try('add', function() return api.nvim_buf_add_highlight(0, -1, name, 0, 0, 1) end)
  try('match', function() return vim.fn.matchadd(name, 'x') > 0 end)
  try('sign', vim.fn.sign_define, 'S', { linehl = name, texthl = name })
  note('sign', vim.fn.sign_getdefined('S'))
  local text = vim.fn.escape((name:gsub('%z', '')), ' ')
  try('link', vim.cmd, 'highlight! link ' .. text .. ' Error')
  try('define', vim.cmd, 'highlight ' .. text .. ' guifg=Red')
  try('syntax', vim.cmd, 'syntax keyword ' .. text .. ' word')
  note('error', vim.v.errmsg)
end
vim.o.termguicolors = true
for i, name in ipairs({ 'Red', '#102030', 'nosuch', '' }) do vim.g['terminal_color_' .. i] = name end
vim.g.terminal_color_5 = 7
local buf = api.nvim_create_buf(true, true)
vim.b[buf].terminal_color_2 = 'Blue'
api.nvim_win_set_buf(0, buf)
local chan = api.nvim_open_term(buf, {})
api.nvim_chan_send(chan, '\27[31ma\27[32mb\27[33mc\27[34md\27[35me\27[36mf')
vim.wait(100)
vim.cmd('redraw')
for col = 0, 5 do note('cell', api.nvim__inspect_cell(1, 0, col)) end
vim.fn.writefile({ vim.json.encode(vim.tbl_map(vim.inspect, out)) }, arg[1])
"""


def run(binary: Path, tmp: Path) -> list:
    (tmp / "probe.lua").write_text(PROBE)
    out = tmp / "out.json"
    out.unlink(missing_ok=True)
    env = editor_env(binary) | {"VIMRUNTIME": str(runtime_for(binary))}
    done = subprocess.run([str(binary), "--clean", "--headless", "-l", str(tmp / "probe.lua"), str(out)],
                          env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=60, check=False)
    return json.loads(out.read_text()) if out.is_file() else [done.stderr.decode(errors="replace")]


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    if not binary.is_file() or not ORACLE.is_file():
        print(f"missing {binary} or {ORACLE}")
        return 1
    with tempfile.TemporaryDirectory(prefix="highlight-names-") as name:
        want, got = run(ORACLE, Path(name)), run(binary, Path(name))
    if len(want) < 100:
        print(f"no result from nvim: {want}")
        return 1
    failed = [(a, b) for a, b in zip(want, got) if a != b]
    for a, b in failed[:10]:
        print(f"FAIL\n  nvim: {a}\n  rvi:  {b}")
    if len(want) != len(got):
        print(f"FAIL {len(want)} records from nvim, {len(got)} from rvi: {got[-1]}")
        return 1
    print(f"{len(want) - len(failed)} of {len(want)} records equal")
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
