#!/usr/bin/env python3
"""`.`, `$`, `%` and offsets of an Ex range count lines, windows, arguments, buffers, tabs or quickfix entries as in nvim."""

from __future__ import annotations

import argparse
import json
import subprocess
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

LUA = r"""
local cmd, fn, api, out = vim.cmd, vim.fn, vim.api, {}
vim.o.swapfile, vim.o.hidden = false, true
local domains = { 'lines', 'windows', 'arguments', 'loaded_buffers', 'buffers', 'tabs', 'quickfix', 'other' }
for _, domain in ipairs(domains) do
  cmd(('command! -range=1 -addr=%s R%s let g:got += [[<line1>, <line2>, <range>]]'):format(domain, domain:gsub('_', '')))
  cmd(('command! -range=%% -addr=%s A%s let g:got += [[<line1>, <line2>, <range>]]'):format(domain, domain:gsub('_', '')))
end
local ranges = { '', '.', '$', '%', '.,$', '+', '-', '.+1', '$-1', '+1,$', '1,.', '2', '1,2', '$,1', '99', '0', '.-9', '$+1', '*', "'a", '/two/', '1;+1' }
local builtin = { 'buffer', 'bdelete', 'argument', 'argdelete', 'tabnext', 'tabmove', 'tabclose', 'wincmd w', 'close', 'cc', 'cdo let g:got += [line(".")]', 'cfdo let g:got += [bufname()]', 'print', 'resize' }
local layouts = {
  empty = '',
  windows = 'split | vsplit | wincmd j',
  arguments = 'args a b c d | argument 2',
  no_arguments_here = 'args a b c | split | arglocal! | silent! argdelete *',
  buffers = 'edit a | edit b | edit c | badd d | badd e | buffer b',
  unloaded = 'edit a | edit b | bunload a | badd z',
  tabs = 'tabnew | split | tabnew | tabprevious',
  quickfix = 'call setqflist([{"filename": "a", "lnum": 1}, {"text": "x"}, {"filename": "a", "lnum": 2}, {"filename": "b", "lnum": 1}]) | cc 3',
  invalid = 'call setqflist([{"text": "x"}, {"text": "y"}])',
}
local names = vim.tbl_keys(layouts)
table.sort(names)
for _, layout in ipairs(names) do
  local function case(text)
    cmd 'silent! tabonly! | silent! only! | silent! argglobal | silent! argdelete * | silent! %bwipeout! | call setqflist([], "f")'
    api.nvim_buf_set_lines(0, 0, -1, true, { 'one', 'two', 'three', 'four' })
    cmd '2'
    cmd(layouts[layout])
    vim.g.got = {}
    local ok, got = pcall(api.nvim_exec2, text, { output = true })
    out[#out + 1] = { layout, text, ok, ok and got.output or tostring(got), vim.g.got, fn.bufname(), fn.winnr(), fn.winnr '$', fn.tabpagenr(), fn.tabpagenr '$', fn.argc(), fn.argidx(), fn.line '.' }
  end
  for _, range in ipairs(ranges) do
    for _, domain in ipairs(domains) do
      case(range .. 'R' .. domain:gsub('_', ''))
      case(range .. 'A' .. domain:gsub('_', ''))
    end
    for _, command in ipairs(builtin) do case(range .. command) end
  end
end
fn.writefile({ vim.json.encode(out) }, vim.env.OUT)
cmd 'qa!'
"""


def run(binary: Path, home: Path) -> list:
    home.mkdir()
    out = home / "out"
    (home / "t.lua").write_text(LUA, encoding="utf-8")
    for name in "ab":
        (home / name).write_text("one\ntwo\nthree\n", encoding="utf-8")
    done = subprocess.run(
        [str(binary), "--clean", "-n", "--headless", "-S", "t.lua", "-c", "cquit"],
        env=editor_env(binary, home, OUT=str(out)),
        cwd=home, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=150,
    )
    if done.returncode or not out.exists():
        raise SystemExit(f"FAIL {binary} ended with {done.returncode}: {done.stderr[-1500:]}")
    return json.loads(out.read_text(encoding="utf-8").replace("\\/", "/").replace(str(home), ""))


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    binary = parser.parse_args().binary.resolve()
    with tempfile.TemporaryDirectory(prefix="address-domains-") as name:
        work = Path(name).resolve()
        got, want = run(binary, work / "rvim"), run(pinned_nvim(), work / "nvim")
    failures = [f"got:  {g}\n  nvim: {w}" for g, w in zip(got, want, strict=True) if g != w]
    if failures:
        raise SystemExit("FAIL ex_address_domains_parity\n" + "\n".join(failures[:12]) + f"\n{len(failures)} of {len(got)} failures")
    print(f"PASS ex_address_domains_parity ({len(got)} commands)")


if __name__ == "__main__":
    main()
