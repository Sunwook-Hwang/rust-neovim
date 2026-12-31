#!/usr/bin/env python3
"""The register, print flags, `!`, `+cmd` and name a command takes from its text have the effect and the error of nvim."""

from __future__ import annotations

import argparse
import json
import subprocess
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

LUA = r"""
local cmd, fn, api, out = vim.cmd, vim.fn, vim.api, {}
vim.o.swapfile, vim.o.hidden, vim.o.more = false, true, false
api.nvim_set_hl(0, 'Known', { fg = '#112233', bold = true })
vim.g.events = {}
for _, event in ipairs { 'ColorSchemePre', 'ColorScheme', 'DirChangedPre', 'DirChanged', 'BufFilePre', 'BufFilePost' } do
  cmd(("au %s * let g:events += ['%s:' .. expand('<amatch>') .. ':' .. expand('<afile>')]"):format(event, event))
end
local commands = {
  -- registers and counts
  '2yank a', '2yank A 2', 'yank 3', 'yank =', 'yank _', 'yank %', 'yank !', '1delete b', '1delete b 2', '1delete 2 b', '1put a',
  '0put! a', 'put =1+1', 'put =', 'put = "x|y"', 'put :', 'put z', '1,2yank "', 'yank c d', 'iput a', 'normal "ap', 'delete 0',
  -- print flags
  '1print', '1print #', '1print l', '1print l#p', '1,2number l', '1list #', '1#', '1,2s/o/0/ #', '1copy 2 #', '1copy . l', '1move 3p',
  '1copy 99', '1move x', '1copy', '1move -9', '1t0', '1,2t.#', '1,2m0 l', '1>l', '1>> #', '2,1print', '|', '2|', '1|p', '99|', '2',
  -- the "!" form and flags that a command has not
  'yank! a', 'print! x', 's!one!two!', '1&&', 'file! x', 'highlight!', 'cd!', 'set! x', 'undo!', 'global!/one/d', '3undo!',
  -- +cmd and ++opt
  'edit +2 b', 'edit +/three b', 'edit +set\\ nu|2 b', 'edit + b', 'edit +$ b', 'edit ++ff=dos +2 b', 'edit ++ff=no b', 'edit ++bad=? b',
  'edit ++bin ++edit b', 'edit ++enc=LATIN1 b', 'edit ++zz b', 'split +2 b', 'split +nosuch b', 'buffer +2 a', 'bnext +3', 'blast +nosuch',
  'sbuffer +2 b', 'argedit +2 a', 'args +2 b a', 'next +3 a b', 'edit +2', 'edit! +3', 'read ++ff=dos b', 'edit ++p', 'edit +2 nosuchfile',
  -- names
  'colorscheme nosuch', 'colorscheme blue', 'colorscheme', 'colorscheme a b', 'colorscheme default', 'colorscheme ../x',
  'highlight Known', 'highlight NoSuch', 'highlight Known guifg=#445566', 'highlight Known guifg=zz', 'highlight Known gui=x', 'highlight link',
  'highlight link A', 'highlight link A Known', 'highlight link A Known x', 'highlight clear Known', 'highlight clear', 'highlight Known foo',
  'highlight Known cterm=', 'highlight default link B Known', 'highlight Kn@wn gui=bold', 'highlight B', "highlight Known guifg='#11'",
  'cd d', 'cd ..', 'cd nosuch', 'lcd d', 'lcd -', 'tcd d', 'cd -', 'cd', 'cd d/', 'cd ./d', 'cd .',
  'file new name', 'file a', 'file b', 'file ./a', 'file', '1file x', '0file x', '0file', 'edit ./b', 'edit d/../b', 'edit b',
}
local function lines_of(text) return (text:gsub('%s+$', '')) end
for _, text in ipairs(commands) do
  cmd 'silent! %bwipeout!'
  cmd('silent! cd ' .. fn.fnameescape(vim.env.WORK))
  cmd 'silent! args a b'
  cmd 'silent! edit! a'
  cmd [=[let @a = "reg\n" | let @b = '' | let g:events = []]=]
  api.nvim_win_set_cursor(0, { 2, 0 })
  local ok, said = pcall(fn.execute, text, '')
  local _, messages = pcall(fn.execute, 'echo v:errmsg')
  out[#out + 1] = {
    text, ok, lines_of(tostring(said)), lines_of(tostring(messages)), api.nvim_buf_get_lines(0, 0, -1, true), api.nvim_win_get_cursor(0),
    fn.bufname '%', fn.bufname '#', fn.getcwd(), fn.argv(), vim.g.events, fn.getreg 'a', fn.getreg 'b', fn.getreg '"',
    vim.bo.fileformat, vim.bo.fileencoding, vim.bo.binary, vim.wo.number, vim.g.colors_name or '', fn.winnr '$',
    api.nvim_get_hl(0, { name = 'Known' }),
  }
  vim.v.errmsg = ''
  cmd 'set nonumber nobinary | silent! only! | silent! highlight clear'
  api.nvim_set_hl(0, 'Known', { fg = '#112233', bold = true })
end
fn.writefile({ fn.json_encode(out) }, vim.env.OUT)
cmd 'qall!'
"""


def run(binary: Path, home: Path) -> list:
    work = home / "w"
    (work / "d").mkdir(parents=True)
    out = home / "out"
    (home / "t.lua").write_text(LUA, encoding="utf-8")
    for name in "ab":
        (work / name).write_text(f"one {name}\ntwo\nthree\nfour\n", encoding="utf-8")
    done = subprocess.run(
        [str(binary), "--clean", "-n", "--headless", "-S", str(home / "t.lua"), "-c", "cquit"],
        env=editor_env(binary, home, OUT=str(out), WORK=str(work), HOME=str(home)),
        cwd=work, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=150,
    )
    if done.returncode or not out.exists():
        raise SystemExit(f"FAIL {binary} ended with {done.returncode}: {done.stderr[-1500:]}")
    return json.loads(out.read_text(encoding="utf-8").replace("\\/", "/").replace(str(home), ""))


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    binary = parser.parse_args().binary.resolve()
    with tempfile.TemporaryDirectory(prefix="argument-texts-") as name:
        work = Path(name).resolve()
        got, want = run(binary, work / "rvim"), run(pinned_nvim(), work / "nvim")
    failures = [f"got:  {g}\n  nvim: {w}" for g, w in zip(got, want, strict=True) if g != w]
    if failures:
        raise SystemExit("FAIL command_argument_texts_parity\n" + "\n".join(failures[:12]) + f"\n{len(failures)} of {len(got)} failures")
    print(f"PASS command_argument_texts_parity ({len(got)} commands)")


if __name__ == "__main__":
    main()
