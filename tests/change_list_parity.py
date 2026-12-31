#!/usr/bin/env python3
"""The change list of a buffer (g; g, :changes getchangelist() and ShaDa) equals nvim."""
from __future__ import annotations

import argparse
import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

DATES = {
    "older changes": "function() return 1700000000 end",
    "older changes one after the other": "function(i) return 1700000000 + i end",
    "newer changes": "function() return os.time() + 100000 end",
}
CASES = {
    "one entry per undo step": "for i = 1, 5 do cut(i * 3, 2) end",
    "one undo step moves its entry": "vim.fn.cursor(2, 1) vim.cmd([[execute "
                                     "\"normal! ixx\\<Down>yy\\<Down>zz\"]])",
    "near and far in one line": "vim.api.nvim_buf_set_lines(0, 0, 1, true, { ('a'):rep(400) }) "
                                "for _, col in ipairs({ 5, 60, 90, 300, 379, 380, 1 }) do cut(1, col) end",
    "'textwidth' decides what is far": "vim.bo.textwidth = 20 vim.api.nvim_buf_set_lines(0, 0, 1, true, { ('a'):rep(400) }) "
                                       "for _, col in ipairs({ 5, 24, 26, 60, 39, 38 }) do cut(1, col) end",
    "quickfix and location list entries move with their lines": """
        result.entries = {}
        local function entries() return { { bufnr = 1, lnum = 3 }, { bufnr = 1, lnum = 10 }, { bufnr = 1, lnum = 20 } } end
        local function look(command)
          vim.cmd(command)
          for _, list in ipairs({ vim.fn.getloclist(0), vim.fn.getqflist() }) do
            table.insert(result.entries, vim.tbl_map(function(entry) return entry.lnum end, list))
          end
        end
        vim.fn.setloclist(0, entries())
        for _, command in ipairs({ '1d', '5,8d', 'split', '2m$', 'wincmd p' }) do look(command) end
        vim.fn.setloclist(0, {}, 'f')
        vim.fn.setqflist(entries())
        look('normal! ggOnew')
        vim.fn.setloclist(0, entries())
        for _, command in ipairs({ '4,6d', 'undo', 'new', '1wincmd w' }) do look(command) end""",
    "a full list": "for i = 1, 130 do cut(i, 1) if i % 40 == 0 then vim.cmd('normal! 30g;') end end",
    "steps through the list": "for i = 1, 9 do cut(i * 7, 2) end "
                              "for _, keys in ipairs({ 'g;', '3g;', 'g,', '99g;', 'g;', '2g,', '99g,', 'g,' }) do step(keys) end",
    "no change": "step('g;') step('g,')",
    "lines go and come": "for i = 1, 9 do cut(i * 7, 2) end "
                         "vim.cmd('10,30delete') vim.cmd('5put =range(20)') vim.cmd('40,45move 2') vim.cmd('lockmarks 1,3delete')",
    "undo and redo": "for i = 1, 5 do cut(i * 7, 2) vim.cmd('normal! dd') end vim.cmd('undo 2') vim.cmd('redo')",
    "two windows": "vim.cmd('split') for i = 1, 5 do cut(i * 7, 2) if i == 3 then step('2g;') vim.cmd('wincmd w') end end",
    "keepjumps": "cut(3, 1) vim.fn.cursor(9, 1) vim.cmd('keepjumps normal! x') cut(20, 1)",
    "changes of another buffer": "local other = vim.fn.bufadd('two') vim.fn.bufload(other) for i = 0, 2 do vim.bo[other].undolevels = 100 vim.api.nvim_buf_set_lines(other, i, i, true, { 'x' }) end "
                                 "result.other = vim.fn.getchangelist(other)",
    "read again": "for i = 1, 5 do cut(i * 7, 2) end vim.cmd('edit!') cut(4, 1)",
    "unloaded and loaded": "for i = 1, 5 do cut(i * 7, 2) end local held = vim.fn.bufnr() "
                           "vim.cmd('new | bunload! ' .. held) result.gone = vim.fn.getchangelist(held) vim.cmd('buffer ' .. held)",
    "wiped out inside an autocommand": "vim.cmd('normal! x') local held = vim.fn.bufnr() vim.api.nvim_create_autocmd('User', { callback = function() "
                                       "vim.cmd('new | bwipeout! ' .. held) result.gone = vim.fn.getchangelist(held) end }) vim.cmd('doautocmd User') "
                                       "vim.cmd('edit three') vim.api.nvim_buf_set_lines(0, 0, -1, true, { 'a', 'b' })",
    "delmarks and :lockmarks": "for i = 1, 3 do cut(i * 7, 2) end vim.cmd('delmarks! | lockmarks 1delete')",
    # The order of a merge depends on the times of the changes, in seconds. So no case leaves it to the
    # clock whether two of them are in the same second: the file says when its changes were made.
    **{f"ShaDa, {when}": f"for i = 1, 5 do cut(i * 7, 2) end vim.cmd('silent write') vim.cmd('wshada! s') date('s', {date}) "
                         "vim.cmd('bwipeout! | edit one') vim.cmd('rshada s') cut(50, 1) vim.cmd('rshada! s') vim.cmd('wshada t') "
                         "vim.cmd('bwipeout! | edit one | rshada t')"
       for when, date in DATES.items()},
    **{f"ShaDa into a full list, {when}": f"for i = 1, 100 do cut(i, 1) end vim.cmd('silent write | wshada! s') date('s', {date}) "
                                          "for i = 101, 110 do cut(i, 1) end vim.cmd('rshada s') vim.cmd('rshada! s')"
       for when, date in DATES.items()},
    "ShaDa into a list with the same times": """
        local function read(name, first, last, step, time)
          local entries = {}
          for line = first, last, step do table.insert(entries, { line, time(line) }) end
          write_changes(name, entries)
          vim.cmd('rshada ' .. name)
          table.insert(result.steps, vim.fn.getchangelist())
        end
        local function same() return 1700000000 end
        read('a', 1, 20, 1, same)
        read('b', 10, 30, 2, same)
        read('c', 30, 30, 1, same)
        read('d', 1, 200, 2, function(line) return 1700000000 + math.floor(line / 50) end)
        read('e', 200, 1, -3, function(line) return 1700000000 + math.floor(line / 50) end)
        read('f', 1, 200, 1, same)""",
    "ShaDa fields of a newer version": "local name = vim.fn.fnamemodify('one', ':p') local entries = {} for i = 1, 3 do "
                                       "local dict = { f = name, l = i * 9, future = { 'kept', i } } "
                                       "vim.list_extend(entries, { 11, 1700000000 + i, #vim.fn.msgpackdump({ dict }, 'B'), dict }) end "
                                       "vim.fn.writefile(vim.fn.msgpackdump(entries, 'B'), 's', 'b') vim.cmd('rshada s') cut(100, 1) "
                                       "vim.cmd('silent write | wshada! t') result.kept = {} local all = vim.fn.msgpackparse(vim.fn.readfile('t', 'B')) "
                                       "for i = 1, #all, 4 do if all[i] == 11 then table.insert(result.kept, { all[i + 3].l, all[i + 3].future or 'none' }) end end "
                                       "vim.cmd('bwipeout!')",
    "windows and buffers closed in nested autocommands": "vim.cmd('edit two | split one | vsplit three | split four') local seen = {} "
                                       "vim.api.nvim_create_autocmd({ 'WinClosed', 'BufWipeout' }, { nested = true, callback = function(ev) "
                                       "table.insert(seen, { ev.event, #vim.api.nvim_list_wins(), #vim.api.nvim_list_bufs() }) "
                                       "if #seen == 1 then vim.cmd('silent! bwipeout! four') vim.cmd('silent! bwipeout! two') end end }) "
                                       "vim.cmd('only') vim.cmd('doautocmd User x') vim.cmd('split | close') cut(1, 1) result.seen = seen",
}
SCRIPT = """
vim.cmd("set nohidden shada='100,<50,s10,h")
vim.fn.writefile(vim.fn.map(vim.fn.range(1, 200), '"line " .. v:val'), 'one')
vim.fn.writefile({ 'b two' }, 'two')
vim.cmd('silent edit one')
local result = { steps = {} }
function _G.step(keys)
  local ok, message = pcall(vim.cmd, 'normal! ' .. keys)
  table.insert(result.steps, { keys, ok, message, vim.api.nvim_win_get_cursor(0) })
end
-- Each cut is an undo step of its own.
function _G.cut(line, col)
  vim.cmd('let &undolevels = &undolevels')
  vim.fn.cursor(line, col)
  vim.cmd('normal! x')
end
-- Dates the changes in a ShaDa file: time(i) is the time of the i-th one.
function _G.date(file, time)
  local entries, count = vim.fn.msgpackparse(vim.fn.readfile(file, 'B')), 0
  for i = 1, #entries, 4 do
    if entries[i] == 11 then
      count = count + 1
      entries[i + 1] = time(count)
    end
  end
  vim.fn.writefile(vim.fn.msgpackdump(entries, 'B'), file, 'b')
end
-- A ShaDa file with changes { line, time } of the current buffer.
function _G.write_changes(file, changes)
  local entries, name = {}, vim.fn.expand('%:p')
  for _, change in ipairs(changes) do
    local mark = { f = name, l = change[1] }
    vim.list_extend(entries, { 11, change[2], #vim.fn.msgpackdump({ mark }, 'B'), mark })
  end
  vim.fn.writefile(vim.fn.msgpackdump(entries, 'B'), file, 'b')
end
local ok, message = pcall(function() @CASE@ end)
result.ok, result.message = ok, tostring(message)
result.changes, result.list = vim.fn.execute('changes'), vim.fn.getchangelist()
result.windows = vim.tbl_map(function(win) return vim.api.nvim_win_call(win, vim.fn.getchangelist) end, vim.api.nvim_list_wins())
step('g;')
result.errmsg = vim.v.errmsg
local out = io.open(vim.env.OUT, 'w') out:write(vim.json.encode(result)) out:close()
vim.cmd('qa!')
"""


def outcome(binary: str, case: str) -> str:
    with tempfile.TemporaryDirectory(prefix="change-list-") as directory:
        (Path(directory) / "script.lua").write_text(SCRIPT.replace("@CASE@", case), encoding="utf-8")
        done = subprocess.run(
            [binary, "--clean", "--headless", "-n", "-c", "luafile script.lua", "-c", "cquit 9"],
            cwd=directory, env=editor_env(binary, directory, OUT="out.json"), capture_output=True, text=True,
            timeout=60, stdin=subprocess.DEVNULL, check=False)
        out = Path(directory) / "out.json"
        if done.returncode or not out.exists():
            return f"exit {done.returncode}: {done.stderr[-300:]}"
        return json.dumps(json.loads(out.read_text(encoding="utf-8")), sort_keys=True)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda path: str(Path(path).resolve()))
    options = parser.parse_args()
    oracle, failures = oracle_path(), 0
    if not oracle:
        print("SKIP: no nvim 0.12.6 to compare with")
        return 0
    for name, case in CASES.items():
        want, got = outcome(oracle, case), outcome(options.binary, case)
        if want != got or want.startswith("exit") or '"ok": false, "other"' in want:
            failures += 1
            print(f"FAIL {name}\n  nvim: {want[:900]}\n  rvim: {got[:900]}")
    print(f"{len(CASES) - failures}/{len(CASES)} cases equal nvim")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
