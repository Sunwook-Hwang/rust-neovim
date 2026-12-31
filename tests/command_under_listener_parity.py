#!/usr/bin/env python3
"""A command on windows, buffers and files goes on as in nvim when a listener in its middle changes them.

Each case is one editor with the files a, b and c, a listener that runs once on an event of the
command, and the command. The listener wipes a buffer, closes a window, goes to another tab page,
edits another file, splits or changes text. The order of the events with their buffers, the
messages, the layout, the cursors, the buffers with their text, the swap files and the files on disk
are compared.

A run takes a sample of the cases and all of KEPT; `--part 0/1` takes every one (about 19000).
"""

import argparse
import json
import random
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from itertools import zip_longest
from pathlib import Path

from _editor_env import editor_env, oracle_path

ACTIONS = [
    "bwipeout! ABUF", "bwipeout!", "bwipeout! b", "close!", "only!", "tabnext", "tabclose!", "edit! e", "enew!", "split", "wincmd p", "buffer! b",
    "bdelete! ABUF", "%delete _", "call setline(1, \"auto\")", "bunload! ABUF",
]  # fmt: skip
# The layouts: m the current buffer is modified, u the buffer b is, n without 'hidden', o one window only.
LAYOUTS = ["", "m", "n", "mn", "o", "om", "u", "on", "mu"]
# The commands with the events that they have in one of the layouts.
COMMANDS = {
    "edit d": "BufAdd BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave",
    "edit": "BufEnter BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter",
    "edit!": "BufEnter BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter",
    "edit #": "BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave",
    "buffer b": "BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave",
    "buffer! c": "BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave",
    "bnext": "BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave",
    "bdelete": "BufDelete BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave WinClosed WinEnter WinLeave",
    "bdelete! b": "BufDelete BufHidden BufUnload BufWinLeave WinClosed",
    "bwipeout": "BufDelete BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave BufWipeout WinClosed WinEnter WinLeave",
    "bwipeout! b": "BufDelete BufHidden BufUnload BufWinLeave BufWipeout WinClosed",
    "split": "WinEnter WinLeave WinNew",
    "split d": "BufAdd BufEnter BufLeave BufReadCmd BufReadPost BufReadPre BufWinEnter WinEnter WinLeave WinNew",
    "vsplit": "WinEnter WinLeave WinNew",
    "close": "BufEnter BufHidden BufLeave BufUnload BufWinLeave WinClosed WinEnter WinLeave",
    "close!": "BufEnter BufHidden BufLeave BufUnload BufWinLeave WinClosed WinEnter WinLeave",
    "only": "BufHidden BufUnload BufWinLeave WinClosed",
    "only!": "BufHidden BufUnload BufWinLeave WinClosed",
    "tabclose": "BufEnter BufHidden BufLeave BufUnload BufWinLeave TabClosed TabEnter TabLeave WinClosed WinEnter WinLeave",
    "tabnew d": "BufAdd BufEnter BufLeave BufReadCmd BufReadPost BufReadPre BufWinEnter TabEnter TabLeave WinEnter WinLeave WinNew",
    "tabonly": "BufHidden BufUnload BufWinLeave TabClosed WinClosed",
    "write": "BufWriteCmd BufWritePost BufWritePre",
    "write! b": "BufWriteCmd BufWritePost BufWritePre",
    "write f": "BufWriteCmd BufWritePost BufWritePre",
    "1,2write f": "FileWritePre",
    "wall": "BufWriteCmd BufWritePost BufWritePre",
    "wall!": "BufWriteCmd BufWritePost BufWritePre",
    "wq": "BufEnter BufHidden BufLeave BufUnload BufWinLeave BufWriteCmd BufWritePost BufWritePre WinClosed WinEnter WinLeave",
    "wq!": "BufEnter BufHidden BufLeave BufUnload BufWinLeave BufWriteCmd BufWritePost BufWritePre WinClosed WinEnter WinLeave",
    "xit": "BufEnter BufHidden BufLeave BufUnload BufWinLeave BufWriteCmd BufWritePost BufWritePre WinClosed WinEnter WinLeave",
    "update": "BufWriteCmd BufWritePost BufWritePre",
    "saveas f": "BufAdd BufWriteCmd BufWritePost BufWritePre",
    "saveas! b": "BufWriteCmd BufWritePost BufWritePre",
    "read b": "FileReadCmd FileReadPost FileReadPre",
    "0read b": "FileReadCmd FileReadPost FileReadPre",
    "argdo s/$/!/e": "BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufWinEnter BufWinLeave",
    "argdo update": "BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave BufWriteCmd BufWritePost BufWritePre",
    "bufdo s/$/!/e": "BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufWinEnter BufWinLeave",
    "bufdo! update": "BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave BufWriteCmd BufWritePost BufWritePre",
    "windo s/$/!/e": "BufEnter BufLeave WinEnter WinLeave",
    "windo update": "BufEnter BufLeave BufWriteCmd BufWritePost BufWritePre WinEnter WinLeave",
    "tabdo windo 1": "BufEnter BufLeave TabEnter TabLeave WinEnter WinLeave",
    "next": "BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave",
    "last!": "BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave",
    "argadd d | last": "BufAdd BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave",
    "checktime": "BufReadCmd BufReadPost BufReadPre FileChangedShell",
    "file b": "BufDelete BufWipeout",
    "quit": "BufEnter BufHidden BufLeave BufUnload BufWinLeave WinClosed WinEnter WinLeave",
    "quit!": "BufEnter BufLeave BufUnload BufWinLeave WinClosed WinEnter WinLeave",
    "sbuffer b": "BufEnter BufLeave BufReadCmd BufReadPost BufReadPre BufWinEnter WinEnter WinLeave WinNew",
    "ball": "BufEnter BufReadCmd BufReadPost BufReadPre BufWinEnter WinEnter WinNew",
    "unhide": "BufEnter BufWinEnter WinEnter WinNew",
    "drop c": "BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave TabEnter TabLeave WinEnter WinLeave",
    "drop d": "BufAdd BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave WinEnter WinLeave WinNew",
    "wnext": "BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave BufWriteCmd BufWritePost BufWritePre",
    "recover b": "BufDelete BufReadPost BufWinEnter BufWipeout",
    "diffsplit b": "BufEnter BufLeave BufReadCmd BufReadPost BufReadPre BufWinEnter WinEnter WinLeave WinNew",
    "pedit d": "BufAdd BufEnter BufLeave BufReadCmd BufReadPost BufReadPre BufWinEnter WinEnter WinLeave WinNew",
    "bunload b": "BufHidden BufUnload BufWinLeave WinClosed",
    "bunload! a": "BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave WinClosed WinEnter WinLeave",
    "badd d": "BufAdd",
    "find d": "BufAdd BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave",
    "cexpr \"b:2:x\"": "BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave",
    "vimgrep /b/j b c": "BufReadCmd BufReadPost BufReadPre BufUnload BufWipeout",
    "lua vim.api.nvim_win_close(0, true)": "BufEnter BufHidden BufLeave BufUnload BufWinLeave WinClosed WinEnter WinLeave",
    "lua vim.api.nvim_win_close(0, false)": "BufEnter BufHidden BufLeave BufUnload BufWinLeave WinClosed WinEnter WinLeave",
    "lua vim.api.nvim_win_close(vim.fn.win_getid(2), true)": "BufEnter BufHidden BufLeave BufUnload BufWinLeave WinClosed WinEnter WinLeave",
    "lua vim.api.nvim_buf_delete(0, {})": "BufDelete BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave BufWipeout WinClosed WinEnter WinLeave",
    "lua vim.api.nvim_buf_delete(0, {force=true})": "BufDelete BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave BufWipeout WinClosed WinEnter WinLeave",
    "lua vim.api.nvim_buf_delete(vim.fn.bufnr(\"b\"), {force=true})": "BufDelete BufHidden BufUnload BufWinLeave BufWipeout WinClosed",
    "lua vim.api.nvim_buf_delete(0, {unload=true, force=true})": "BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave WinClosed WinEnter WinLeave",
    "lua vim.api.nvim_open_win(vim.fn.bufnr(\"b\"), true, {relative=\"editor\",row=1,col=1,width=9,height=3})": "BufEnter BufLeave BufReadCmd BufReadPost BufReadPre BufWinEnter WinEnter WinLeave WinNew",
    "lua vim.api.nvim_open_win(vim.fn.bufnr(\"b\"), false, {split=\"left\"})": "BufReadCmd BufReadPost BufReadPre BufWinEnter WinNew",
    "lua vim.api.nvim_open_win(0, true, {split=\"right\", win=vim.fn.win_getid(1)})": "BufEnter BufLeave BufWinEnter WinEnter WinLeave WinNew",
    "lua vim.api.nvim_win_set_buf(0, vim.fn.bufnr(\"b\"))": "BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave",
    "lua vim.api.nvim_win_set_buf(vim.fn.win_getid(vim.fn.winnr(\"$\")), vim.fn.bufnr(\"c\"))": "BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave",
    "lua vim.api.nvim_set_current_buf(vim.fn.bufnr(\"c\"))": "BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave",
    "lua vim.api.nvim_set_current_tabpage(vim.api.nvim_list_tabpages()[2] or 0)": "BufEnter BufLeave TabEnter TabLeave WinEnter WinLeave",
    "lua vim.api.nvim_buf_call(vim.fn.bufnr(\"b\"), function() vim.cmd(\"write! g\") end)": "BufWriteCmd BufWritePost BufWritePre",
    "lua vim.api.nvim_win_call(vim.fn.win_getid(vim.fn.winnr(\"$\")), function() vim.cmd(\"edit! d\") end)": "BufAdd BufEnter BufHidden BufLeave BufReadCmd BufReadPost BufReadPre BufUnload BufWinEnter BufWinLeave",
}  # fmt: skip
# These differed once: the listener wipes out the buffer that is about to get the name.
KEPT = [
    [event, "bwipeout!", command, layout, nested, False]
    for event in ("BufDelete", "BufWipeout")
    for command in ("file b", "recover b")
    for layout in ("o", "on", "om")
    for nested in (True, False)
]
SCRIPT = r"""
local api, fn = vim.api, vim.fn
local event, action, command, layout, nested, swap = unpack(vim.json.decode(vim.env.CASE))
vim.cmd('set nofsync shortmess=aoOTI nomore hidden noautoread')
vim.o.swapfile = swap
vim.o.directory = '.'
if layout:find('n') then vim.o.hidden = false end
if layout:find('o') then
  vim.cmd('silent edit a | silent 2 | silent args a b c')
else
  vim.cmd('silent args a b c | silent edit b | 3 | silent edit a | 2 | silent split b | wincmd p | silent tabnew c | tabprevious')
end
if layout:find('m') then api.nvim_buf_set_lines(0, 0, 1, true, { 'changed a' }) end
if layout:find('u') then api.nvim_buf_set_lines(fn.bufnr('b'), 0, 0, true, { 'changed b' }) end
if event == 'FileChangedShell' then
  local f = io.open('a', 'w') f:write('other\ntext\nof a\nthat is longer\n') f:close()
end
local log, left = {}, 1
local function name(b) return api.nvim_buf_is_valid(b) and fn.fnamemodify(api.nvim_buf_get_name(b), ':t') or 'gone' end
api.nvim_create_autocmd({ 'BufLeave', 'BufEnter', 'WinLeave', 'WinEnter', 'WinClosed', 'WinNew', 'BufHidden', 'BufUnload', 'BufDelete', 'BufWipeout', 'BufReadPre',
  'BufReadPost', 'BufWinEnter', 'BufWinLeave', 'BufWritePre', 'BufWritePost', 'TabClosed', 'TabLeave', 'TabEnter', 'TabNew', 'BufAdd', 'BufNew', 'FileChangedShell',
  'FileChangedShellPost', 'FileReadPre', 'FileReadPost', 'FileWritePre', 'FileWritePost', 'BufFilePre', 'BufFilePost', 'SwapExists', 'BufModifiedSet' }, {
  callback = function(ev) log[#log + 1] = ev.event .. ':' .. fn.fnamemodify(ev.match, ':t') .. ':' .. name(ev.buf) .. ':' .. name(0) .. ':' .. fn.winnr() end })
if event ~= 'none' then
  api.nvim_create_autocmd(event, { nested = nested, callback = function(ev)
    if left == 0 then return end
    left = left - 1
    log[#log + 1] = '{'
    local ok, err = pcall(vim.cmd, (action:gsub('ABUF', ev.buf)))
    log[#log + 1] = '}' .. (ok and '' or tostring(err))
    if event == 'FileChangedShell' then vim.v.fcs_choice = 'reload' end
  end })
end
local ok, err = pcall(vim.cmd, command)
log[#log + 1] = 'END ' .. (ok and '' or tostring(err))
left = 0
vim.o.eventignore = 'all'
local wins, state = {}, {}
for t, tab in ipairs(api.nvim_list_tabpages()) do for w, win in ipairs(api.nvim_tabpage_list_wins(tab)) do
  wins[win] = t .. '.' .. w
  local buf = api.nvim_win_get_buf(win)
  local c = api.nvim_win_get_cursor(win)
  state[#state + 1] = ('win %s %s %d,%d top %d %dx%d alt %s'):format(wins[win], name(buf), c[1], c[2], fn.line('w0', win), api.nvim_win_get_width(win), api.nvim_win_get_height(win),
    fn.win_execute(win, 'echo expand("#:t")'):gsub('\n', ''))
end end
state[#state + 1] = 'cur ' .. wins[api.nvim_get_current_win()] .. ' ' .. vim.inspect(fn.winlayout()):gsub('%s+', ''):gsub('%d%d%d%d', function(w) return wins[tonumber(w)] end)
for _, b in ipairs(fn.getbufinfo()) do
  state[#state + 1] = ('buf %d %s listed %d loaded %d hidden %d changed %d lnum %d ro %s swap %s windows %d: %s'):format(b.bufnr, fn.fnamemodify(b.name, ':t'), b.listed, b.loaded, b.hidden, b.changed,
    b.lnum, tostring(vim.bo[b.bufnr].readonly), fn.fnamemodify(fn.swapname(b.bufnr), ':t'), #b.windows, table.concat(b.loaded == 1 and api.nvim_buf_get_lines(b.bufnr, 0, -1, true) or {}, '/'))
end
state[#state + 1] = 'args ' .. fn.argidx() .. ' ' .. table.concat(fn.argv(), ' ')
state[#state + 1] = 'messages ' .. fn.execute('messages'):gsub('\n', '/')
for _, f in ipairs(fn.sort(fn.readdir('.'))) do if not f:find('sw[a-z]$') then state[#state + 1] = 'file ' .. f .. ' ' .. table.concat(fn.readfile(f), '/') end end
local f = io.open('../out', 'w')
f:write(table.concat(log, '\n'), '\n', table.concat(state, '\n'), '\n') f:close()
vim.cmd('qa!')
"""


def cases() -> list[list]:
    every = []
    for command, events in COMMANDS.items():
        for event in events.split():
            for action in ACTIONS:
                pick = random.Random(f"{event}|{action}|{command}")
                for layout in pick.sample(LAYOUTS, 2):
                    every.append([event, action, command, layout, pick.random() < 0.7, pick.random() < 0.34])
    random.Random(7).shuffle(every)
    return every


def outcome(binary: str, script: Path, case: list) -> list[str]:
    with tempfile.TemporaryDirectory(prefix="command-listener-") as top:
        home = Path(top).resolve()
        work = home / "w"
        work.mkdir()
        for name, text in {"a": "a1\na2\na3\na4\n", "b": "b1\nb2\nb3\n", "c": "c1\nc2\n", "d": "d1\nd2\n", "e": "e1\n"}.items():
            (work / name).write_text(text)
        command = [binary, "--clean", "--headless", "-i", "NONE", "-S", str(script)]
        env = editor_env(binary, home, CASE=json.dumps(case))
        try:
            done = subprocess.run(command, cwd=work, env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=30)
        except subprocess.TimeoutExpired:
            return ["HANG"]
        out = home / "out"
        if not out.exists():
            return [f"{'CRASH' if done.returncode < 0 else 'ENDED'} {done.returncode}"]
        return out.read_text(errors="replace").replace(str(home), "<home>").splitlines()


def broken(seen: list[str]) -> bool:
    return seen[0].startswith(("CRASH", "HANG"))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", nargs="?", default="build/reovim/bin/nvim")
    parser.add_argument("--part", default="0/75", help="which part of the cases, as 3/75")
    args = parser.parse_args()
    binary, oracle = str(Path(args.binary).resolve()), str(oracle_path())
    part, parts = map(int, args.part.split("/"))
    todo = KEPT + cases()[part::parts]
    failed = 0
    with tempfile.TemporaryDirectory(prefix="command-listener-script-") as top, ThreadPoolExecutor(2) as pool:
        script = Path(top) / "case.lua"
        script.write_text(SCRIPT)
        for case, (got, want) in zip(todo, pool.map(lambda c: (outcome(binary, script, c), outcome(oracle, script, c)), todo)):
            # Where nvim itself crashes or never ends it is enough to go on.
            if got == want or (broken(want) and not broken(got)):
                continue
            failed += 1
            print(json.dumps(case))
            for ours, theirs in list(p for p in zip_longest(got, want) if p[0] != p[1])[:3]:
                print(f"  rvim {ours}\n  nvim {theirs}")
    print(f"command_under_listener_parity: {len(todo)} cases, {failed} differ")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
