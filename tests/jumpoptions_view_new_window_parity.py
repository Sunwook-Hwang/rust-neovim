#!/usr/bin/env python3
"""'jumpoptions' with "view": a buffer that is shown again fills its window as in nvim 0.12.6. A
buffer that was never left has no stored view; it was taken for "the mark is at the top", so a
buffer whose text had grown above the cursor showed only its last line in an otherwise empty window.

Every way to open the buffer, to change its text while it is shown elsewhere, and to show it again
is compared with the oracle: cursor, top line, skipped columns and the drawn text of each window.

    jumpoptions_view_new_window_parity.py <editor binary>
"""
from __future__ import annotations

import json
import random
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local dir = ...
vim.cmd('set shada= noswapfile hidden showtabline=0 laststatus=0 lines=16 columns=40 nomore')
local lines = {}
for i = 1, 60 do lines[i] = 'line ' .. i .. (i % 7 == 0 and (' long'):rep(12) or '') end
vim.fn.writefile(lines, dir .. '/file.txt')
vim.fn.writefile({ 'one', 'two' }, dir .. '/short.txt')
vim.fn.writefile({ 'base' }, dir .. '/base.txt')

local open = {
  { 'new', 'enew' },
  { 'file', 'edit file.txt' },
  { 'last line', 'edit file.txt | normal! G' },
  { 'middle', 'edit file.txt | normal! 30Gzt5j' },
  { 'left once', 'edit file.txt | normal! 30Gzt5j | edit short.txt | buffer #' },
  { 'skipped', 'set nowrap& smoothscroll | edit file.txt | exe "normal! 28Gzt\\<C-E>" | normal! 5j' },
  { 'added', 'badd file.txt' },
  { 'read before', '0read file.txt | edit! file.txt' },
  { 'written before', '0read file.txt | write! copy.txt | edit! copy.txt' },
}
local change = {
  { 'nothing', '' },
  { 'grown above', 'call appendbufline(BUF, 0, map(range(100), "string(v:val)"))' },
  { 'grown below', 'call appendbufline(BUF, "$", map(range(100), "string(v:val)"))' },
  { 'cut above', 'silent! call deletebufline(BUF, 1, 20)' },
  { 'cut below', 'silent! call deletebufline(BUF, 20, "$")' },
  { 'emptied', 'silent call deletebufline(BUF, 1, "$")' },
  { 'cut on entry', 'autocmd BufEnter <buffer=BUF> ++once silent! call deletebufline(BUF, 1, 3)' },
  { 'grown on entry', 'autocmd BufWinEnter <buffer=BUF> ++once call appendbufline(BUF, 0, range(30))' },
}
local show = {
  { ':buffer', 'new | buffer BUF' },
  { ':buffer in tab', 'tabnew | buffer BUF' },
  { ':sbuffer', 'sbuffer BUF' },
  { ':vert sbuffer', 'vertical sbuffer BUF' },
  { ':tab sbuffer', 'tab sbuffer BUF' },
  { ':split', 'split' },
  { 'CTRL-^', 'edit short.txt | exe "normal! \\<C-^>"' },
  { 'CTRL-O', 'edit short.txt | exe "normal! \\<C-O>"' },
  { 'CTRL-O CTRL-I', 'edit short.txt | exe "normal! G\\<C-O>\\<C-O>" | exe "normal! 1\\<C-I>"' },
  { 'CTRL-O in new window', 'split short.txt | exe "normal! \\<C-O>\\<C-O>"' },
  { 'win_execute', 'let w = win_getid() | new | call bufload(BUF) | call win_execute(w, "enew | buffer BUF")' },
  { 'nvim_win_set_buf', 'new | call nvim_win_set_buf(0, BUF)' },
  { 'nvim_open_win', 'call nvim_open_win(BUF, 1, #{relative: "editor", row: 1, col: 2, width: 20, height: 7})' },
  { ':bnext', 'edit short.txt | bprevious | bnext | buffer BUF' },
  { ':edit #', 'edit short.txt | edit #' },
  { ':drop', 'new | silent! drop file.txt' },
}

local function state()
  local all = {}
  vim.cmd('redraw!')
  for _, win in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
    local info, drawn = vim.fn.getwininfo(win)[1], {}
    local view = vim.api.nvim_win_call(win, vim.fn.winsaveview)
    for row = info.winrow, info.winrow + info.height - 1 do
      local cells = {}
      for col = 1, info.width do cells[col] = vim.fn.screenstring(row, info.wincol + col - 1) end
      drawn[#drawn + 1] = (table.concat(cells):gsub('%s+$', ''))
    end
    all[#all + 1] = { info.height, info.topline, info.botline, view.lnum, view.col, view.skipcol, drawn }
  end
  return all
end

local result = {}

-- The buffer the editor starts with, then steps that each go on from the windows of the one before.
vim.o.jumpoptions = 'view'
for _, command in ipairs(STEPS) do
  local buf = vim.fn.bufnr('%')
  local ok, message = pcall(vim.cmd, (command:gsub('BUF', buf)))
  result[#result + 1] = { 'step ' .. command, ok or message:gsub('^.-Vim', 'Vim'), state() }
end
for _, option in ipairs({ '', 'view', 'stack,view' }) do
  for _, o in ipairs(open) do
    for _, c in ipairs(change) do
      for _, s in ipairs(show) do
        vim.cmd('silent! tabonly! | silent! only! | clearjumps | enew | set wrap& smoothscroll& | silent! bufdo bwipeout!')
        vim.cmd('edit base.txt') -- a buffer with text is not reused by the next one
        vim.o.jumpoptions = option
        vim.v.errmsg = ''
        vim.cmd(o[2])
        vim.cmd('redraw')
        local buf = tostring(o[1] == 'added' and vim.fn.bufnr('file.txt') or vim.fn.bufnr('%'))
        if o[1] == 'added' then vim.fn.bufload('file.txt') end
        local ok, message = true, ''
        for _, command in ipairs({ c[2], s[2] }) do
          ok, message = pcall(vim.cmd, (command:gsub('BUF', buf)))
          if not ok then break end
        end
        local name = ('%q | %s | %s | %s'):format(option, o[1], c[1], s[1])
        result[#result + 1] = { name, ok or message:gsub('^.-Vim', 'Vim'), state() }
      end
    end
  end
end
vim.fn.writefile({ vim.json.encode(result) }, dir .. '/result.json')
vim.cmd('qall!')
"""


GROW = 'call appendbufline(BUF, 0, map(range(100), "string(v:val)"))'
STEP = [
    GROW, 'call appendbufline(BUF, "$", ["a", "b", "c"])', "silent! call deletebufline(BUF, 2, 30)", "0read file.txt",
    "new", "split", "vnew", "enew!", "tabnew", "edit! file.txt", "edit! short.txt", "split file.txt", "buffer #",
    "silent! bnext", "silent! bprevious", "silent! sbnext", "sbuffer BUF", "tab sbuffer BUF", "new | buffer BUF",
    "tabnew | buffer BUF", "only!", "silent! tabonly!", "wincmd w", "wincmd p", "normal! G", "normal! 30Gzt5j",
    "normal! gg", 'exe "normal! \\<C-O>"', 'exe "normal! 1\\<C-I>"', "%bwipeout!", "wincmd =",
]  # fmt: skip


def steps() -> list[str]:
    pick = random.Random(230)
    result = [GROW, "new | buffer 1", "only!"]
    for _ in range(100):
        # Few windows and buffers at a time, so that every window has room for some lines.
        result += pick.choices(STEP, k=8) + ["silent! tabonly! | only!"]
    return result


def run(binary: Path) -> list:
    with tempfile.TemporaryDirectory() as directory:
        home = Path(directory).resolve()
        script = home / "script.lua"
        known = f"local dir = '{home}'\nlocal STEPS = vim.json.decode([=[{json.dumps(steps())}]=])"
        script.write_text(SCRIPT.replace("local dir = ...", known), encoding="utf-8")
        command = [str(binary), "--clean", "-n", "-i", "NONE", "--headless", "-S", str(script)]
        done = subprocess.run(
            command, cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL, capture_output=True, timeout=120
        )
        if not (home / "result.json").exists():
            raise SystemExit(f"FAIL {binary}: no result: {done.stderr[-600:]!r}")
        return json.loads((home / "result.json").read_text(encoding="utf-8"))


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    with ThreadPoolExecutor(2) as pool:
        actual, expected = pool.map(run, (Path(sys.argv[1]).resolve(), Path(oracle_path())))
    assert len(actual) == len(expected)
    failures = [f"{a[0]}\n  editor {a[1:]}\n  oracle {e[1:]}" for a, e in zip(actual, expected) if a != e]
    print("\n".join(failures[:6]))
    print(f"{'FAIL' if failures else 'PASS'} {len(expected)} cases, {len(failures)} differ")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
