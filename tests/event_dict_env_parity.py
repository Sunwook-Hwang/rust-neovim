#!/usr/bin/env python3
"""v:event of an autocommand and the environment of a job agree with nvim 0.12.6.

Every event that fills v:event gives the same dictionary, and its items can be neither changed nor
deleted. jobstart() merges `env` into the environment of the editor, or into an empty one, and adds
what a terminal needs.
Usage: event_dict_env_parity.py [rvi-binary]
"""
from __future__ import annotations

import json
import re
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path
from grid_ascii_runs_regression import Session

ROOT = Path(__file__).resolve().parents[1]
SETUP = r"""
let g:seen = []
func Attempt(command)
  try
    exe a:command
    return 'done'
  catch
    return substitute(v:exception, '^Vim[^:]*:', '', '')
  endtry
endfunc
func Event(name)
  let l:row = [a:name, expand('<amatch>') =~ '^\d\+$' ? 'window' : fnamemodify(expand('<amatch>'), ':t'), string(v:event)]
  for l:key in sort(keys(v:event))[:1]
    for l:command in ['let v:event[l:key] = 1', 'unlet v:event[l:key]', 'call remove(v:event, l:key)',
          \ 'call extend(v:event, {l:key : 1})', 'call filter(v:event, 0)', 'call map(v:event, 1)', 'let v:event.more = 1']
      let l:row += [Attempt(substitute(l:command, 'l:key', string(l:key), 'g'))]
    endfor
  endfor
  let g:seen += [l:row + [string(v:event)]]
endfunc
for s:name in ['WinScrolled', 'WinResized', 'TextYankPost', 'ModeChanged', 'DirChanged', 'DirChangedPre', 'RecordingLeave',
      \ 'CmdlineEnter', 'CmdlineLeave', 'CompleteChanged', 'CompleteDone', 'InsertCharPre']
  exe 'au ' . s:name . ' * call Event("' . s:name . '")'
endfor
" An event that sets `abort` stops the command line, so directories change with keys.
nnoremap <F2> <Cmd>lcd /<CR>
nnoremap <F3> <Cmd>cd /usr<CR>
nnoremap <F4> <Cmd>tcd bin<CR>
call setline(1, map(range(200), '"word" . v:val'))
"""
KEYS = ["<C-e>", "3<C-e>", "<C-y>", "<C-w>s", "<C-e>", "<C-w>v", "<C-f>", "<C-w>3+", "<C-w>o", "yy", "dw", "\"ayip", "vjy", "<C-v>jy", "qaxq",
        "Goword<C-n><C-n><C-y><Esc>", "oword1<C-p><C-e><Esc>", ":echo 1<CR>", "<F2>", "<F3>", "<F4>", "gg"]
JOBS = [{}, {"env": {}}, {"env": {"A": "1", "LANG": "x"}}, {"env": {"A": 1, "B": ""}}, {"env": {"A": "1"}, "clear_env": True}, {"clear_env": True},
        {"env": {"HOME": "/h", "TERM": "t", "NVIM": "n"}}, {"pty": True}, {"pty": True, "env": {"A": "1", "COLORTERM": "c"}},
        {"pty": True, "clear_env": True}, {"pty": True, "env": {"TERM": "t"}, "clear_env": True}, {"env": {f"KEY{i}": str(i) for i in range(40)}},
        {"env": []}, {"env": "A=1"}, {"env": {"A": [1]}}]
JOB = r"""
local lines = {}
local take = function(_, data) vim.list_extend(lines, data) end
local ok, job = pcall(vim.fn.jobstart, { '/usr/bin/env' }, vim.tbl_extend('force', ..., { on_stdout = take, stdout_buffered = not (...).pty }))
if not ok then return { (job:gsub('^.-E', 'E')) } end
vim.fn.jobwait({ job })
vim.wait(50)
return vim.split(table.concat(lines, '\n'):gsub('\r', ''), '\n')
"""

# Paths that belong to the editor under test.
OWN = re.compile(r"^((NVIM|PATH|VIMRUNTIME|__RVIM_TEST_CLIPBOARD)=)/.*")


def run(binary: str, directory: Path) -> list[str]:
    directory.mkdir()
    session = Session(binary, editor_env(binary, directory))
    rows: list[str] = []
    try:
        session.request("nvim_ui_attach", [80, 24, {"ext_linegrid": True, "rgb": True}])
        session.request("nvim_exec2", [SETUP, {}])
        for keys in KEYS:
            session.request("nvim_input", [keys])
            session.settle()
            seen = session.request("nvim_eval", ["remove(g:, 'seen')"])
            session.request("nvim_command", ["let g:seen = []"])
            rows += [f"{keys}: {json.dumps(row)}" for row in seen] or [f"{keys}: no event"]
        for options in JOBS:
            lines = session.request("nvim_exec_lua", [JOB, [options]], 60)
            shown = {OWN.sub(r"\1", line).replace(str(directory), "DIR") for line in lines if line}
            rows += [f"{json.dumps(options)[:60]}: {line}" for line in sorted(shown)] + [f"{len(shown)} variables"]
    finally:
        session.close()
    return rows


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve())
    with tempfile.TemporaryDirectory() as directory:
        want = run(str(oracle_path()), Path(directory) / "nvim")
        got = run(rvim, Path(directory) / "rvim")
    different = [(a, b) for a, b in zip(want, got) if a != b]
    for a, b in different[:6]:
        print(f"  nvim: {a[:400]}\n  rvim: {b[:400]}")
    events = sum("no event" not in row for row in want)
    if different or len(want) != len(got) or events < 100:
        print(f"FAIL: {len(different)} of {len(want)} rows differ ({len(got)} from rvim)")
        return 1
    print(f"PASS: {len(want)} rows of events and job environments agree")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
