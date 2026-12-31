#!/usr/bin/env python3
"""A file changed on disk is read again ('autoread' and :checktime, :edit) by a BufReadCmd handler:
the windows show the new text of the buffer, also when the handler reads nothing. The old text
stayed on the screen.

The buffer, its options and the undo state are compared with the nvim 0.12.6 oracle after each
reload. The screen is compared with the buffer: nvim itself leaves the old text there unless a line
was changed before the reload.

    reload_read_handler_screen_parity.py <editor binary>
"""
from __future__ import annotations

import itertools
import json
import os
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path
from embed_input_flush_parity import EmbedSession

HANDLERS = {
    "no handler": "",
    "reads nothing": "autocmd BufReadCmd * let g:ran = 1",
    "sets lines": "autocmd BufReadCmd * call setline(1, ['from', 'handler'])",
    "reads the file": "autocmd BufReadCmd * execute 'read' expand('<afile>') | 1delete _",
    "fails": "autocmd BufReadCmd * throw 'no'",
    "FileChangedShell": "autocmd FileChangedShell * let v:fcs_choice = 'edit'",
}
BEFORE = {"unchanged": (), "edited and written": ("normal! 3Gx", "write")}
RELOAD = {"checktime": ("checktime",), "edit": ("edit!",), "two windows": ("split other", "checktime")}
ON_DISK = ("new on disk\n", "")
COMMAND = """
local ok, message = pcall(vim.cmd, ...)
vim.g.log = (vim.g.log or '') .. (ok and '' or message:gsub('\\n.*', '')) .. ';'
vim.cmd('redraw')
"""
STATE = """
local buf = vim.fn.bufnr('a.txt')
local shown, drawn = {}, {}
for _, win in ipairs(vim.fn.win_findbuf(buf)) do
  local info = vim.fn.getwininfo(win)[1]
  for row = info.winrow, info.winrow + info.height - 1 do
    local cells = {}
    for col = 1, info.width do cells[col] = vim.fn.screenstring(row, info.wincol + col - 1) end
    shown[#shown + 1] = (table.concat(cells):gsub('%s+$', ''))
    local line = info.topline + row - info.winrow
    drawn[#drawn + 1] = vim.fn.getbufline(buf, line)[1] or '~'
  end
end
local bo, tree = vim.bo[buf], vim.fn.undotree(buf)
return vim.json.encode({
  { vim.g.log, bo.modified, bo.readonly, tree.seq_cur, #tree.entries, vim.v.errmsg, vim.fn.getcurpos() },
  { vim.api.nvim_buf_get_lines(buf, 0, -1, false), drawn }, shown,
})
"""


def reload(binary: Path, case: tuple[str, str, str, str]) -> tuple[list, list[list[str]], list[str]]:
    handler, before, way, on_disk = case
    with tempfile.TemporaryDirectory() as directory:
        home = Path(directory).resolve()
        file = home / "a.txt"
        file.write_text("".join(f"OLD {number}\n" for number in range(1, 31)), encoding="ascii")
        os.utime(file, (1e9, 1e9))
        # A slow start: the file must not change on disk before the editor has read it.
        options = f"cd {home} | set autoread noswapfile shortmess+=A | lua vim.uv.sleep(20)"
        command = [str(binary), "--clean", "-n", "-i", "NONE", "--embed", "--cmd", options, str(file)]
        editor = EmbedSession(command, editor_env(binary, home))
        try:
            editor.attach_ui(60, 16, {"rgb": True, "ext_linegrid": True})
            for line in filter(None, (HANDLERS[handler], *BEFORE[before])):
                editor.request("nvim_exec_lua", [COMMAND, [line]])
            file.write_text(on_disk, encoding="ascii")
            os.utime(file, (2e9, 2e9))
            for line in RELOAD[way]:
                editor.request("nvim_exec_lua", [COMMAND, [line]])
            state, text, shown = json.loads(editor.request("nvim_exec_lua", [STATE, []]))
        finally:
            editor.close()
    return json.loads(json.dumps(state).replace(str(home), "HOME")), text, shown


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    binary, oracle = Path(sys.argv[1]).resolve(), Path(oracle_path())
    cases = list(itertools.product(HANDLERS, BEFORE, RELOAD, ON_DISK))
    failures = []
    with ThreadPoolExecutor(3) as pool:
        wanted = pool.map(lambda case: reload(oracle, case), cases)
        for case, want, got in zip(cases, wanted, pool.map(lambda case: reload(binary, case), cases)):
            _, (_, drawn), shown = got
            if got[:2] != want[:2]:
                failures.append(f"{case}\n  oracle {want[:2]}\n  got    {got[:2]}")
            if binary != oracle.resolve() and shown != drawn:
                failures.append(f"{case}\n  buffer {drawn}\n  screen {shown}")
    for failure in failures[:8]:
        print("FAIL", failure)
    print(f"{len(cases)} reloads, {len(failures)} failures")
    return bool(failures)


if __name__ == "__main__":
    raise SystemExit(main())
