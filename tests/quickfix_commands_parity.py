#!/usr/bin/env python3
"""The quickfix and location list commands do what nvim does: result, title, position, messages, errors, events."""

from __future__ import annotations

import argparse
import json
import subprocess
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

LUA = r"""
local api, fn, cmd, out = vim.api, vim.fn, vim.cmd, {}
vim.o.more, vim.o.swapfile, vim.o.errorformat = false, false, '%f:%l:%c:%m,%f:%l:%m'
local long = ('x'):rep(3000)
fn.writefile({ 'one a', 'two b', 'three a', 'four a a' }, 'f1')
fn.writefile({ 'a one', 'b', 'c a' }, 'f2')
fn.writefile({ 'f1:1:1:first', 'text', 'f1:3:2:third', 'f2:1:1:other', 'f2:3:9:last' }, 'errors')
fn.writefile({ 'nothing here' }, 'plain')
fn.writefile({ 'f1:1:1:cr\r', '', 'f1:2:1:nul\nrest', 'f1:3:1:' .. ('y'):rep(1021), 'f1:4:1:' .. long, 'f2:1:1:no line end' }, 'odd', 'b')
fn.mkdir('doc', 'p')
fn.writefile({ 'zebra help' }, 'doc/z.txt')
cmd 'filetype off | syntax off'
vim.g.editorconfig = false
vim.o.runtimepath = fn.getcwd()
vim.o.makeprg, vim.o.grepprg, vim.o.shellpipe = 'cat', 'cat', '>'
local events = {}
api.nvim_create_autocmd({ 'QuickFixCmdPre', 'QuickFixCmdPost' }, { callback = function(e) events[#events + 1] = { e.event, e.match } end })
local load = { 'Xgetfile errors', 'Xgetfile plain', 'Xgetexpr []', 'Xgetexpr ["f1:2:1:expr", "f2:2:1:more"]' }
local lines = {
  'Xfile errors', 'Xgetfile errors', 'Xaddfile errors', 'Xfile missing', 'Xfile! plain', 'Xfile',
  'Xexpr ["f1:2:2:e"]', 'Xgetexpr "f1:4:1:g"', 'Xaddexpr ["f2:3:1:h"]', 'Xexpr 5', 'Xexpr {}', 'Xexpr nosuch', 'Xexpr []', 'Xgetexpr "' .. long .. '"',
  'edit errors|Xbuffer', 'edit errors|Xgetbuffer', 'edit errors|1,3Xaddbuffer', 'edit errors|1,99Xbuffer', 'Xbuffer 999', 'Xbuffer x', 'edit errors|Xbuffer 1 ',
  'Xfile odd', 'Xgetfile odd|Xaddfile odd', 'Xfile doc', 'edit odd|Xbuffer', 'edit errors|edit f2|Xbuffer 0', '0Xbuffer', 'edit f2|bunload f1|exe "Xbuffer" bufnr("f1")',
  'setlocal errorformat=%l:%m|Xgetfile errors', 'setlocal errorformat=%f:%m|Xgetexpr ["f1:2:2:e"]', 'setlocal errorformat=%f|Xmake! errors',
  'edit errors|setlocal errorformat=%f:%m|edit f2|Xbuffer 0', 'setlocal grepformat=%f:%m|Xgrep! errors', 'setlocal errorformat=%f:%m|Xgrep! errors',
  'set errorformat=%+P[%f],(%l)%m,%-Q]|Xgetexpr ["[f1] (3)x", "(2)y", "]", "[f2]", "[f1]  "]|set errorformat=%f:%l:%c:%m,%f:%l:%m',
  'let g:log += [setqflist([], " ", #{lines: ["f1:1:1:a"], efm: v:_null_string}), setqflist([], " ", #{lines: ["f1:1:1:a"], efm: ""})]',
  'let g:log += [setqflist([], " ", #{lines: ["f1:1:1:a", 3, "b"], efm: "%m"}), getqflist(#{lines: ["f1|2"], efm: "%f|%l"}).items]',
  'let g:log += [getqflist(#{lines: ["a"], efm: v:_null_string}), getqflist(#{lines: ["a"], efm: 3}), getqflist(#{lines: v:_null_list}).items]',
  'let g:log += [setqflist([])]',
  'let g:log += [setqflist(v:_null_list, "r")]',
  'let g:log += [setqflist([], "x")]',
  'let g:log += [setqflist([], v:_null_string)]',
  'let g:log += [setqflist({})]',
  'let g:log += [setqflist([], " ", 3)]',
  'let g:log += [setqflist([], " ", v:_null_dict)]',
  'let g:log += [setqflist([], " ", v:_null_string)]',
  'let g:log += [setqflist([{}, 3, #{bufnr: 999, text: "t"}], " ")]',
  'let g:log += [setqflist([{}], "a", #{title: "t"})]',
  'let g:log += [setqflist([{}], "r", "named")]',
  'let g:log += [setqflist([], "f", 1)]',
  'let g:log += [setloclist(99, [])]',
  'let g:log += [getloclist(99)]',
  'let g:log += [getloclist(0, 3)]',
  'let g:log += [getqflist(v:_null_dict)]',
  'let g:log += [[setloclist(0, [], "r", #{title: "T", items: [#{filename: "f1", lnum: 2}], idx: "$", context: [1]}), getloclist(0, #{all: 1}).title]]',
  'let g:log += [getqflist(#{title: 0, quickfixtextfunc: 0})]',
  'let g:log += [setqflist([], "a", #{nr: "$", title: 3})]',
  'let g:log += [setqflist([], "r", #{quickfixtextfunc: {d -> ["x", 3, v:true]}}), type(getqflist(#{quickfixtextfunc: 0}).quickfixtextfunc)]|Xopen|let g:log += [getline(1, "$")]',
  'let g:what = #{items: [#{filename: "f1", lnum: 1}], title: "late"}|Xopen|exe "au BufReadPost,FileType * silent! unlet g:what.title"|let g:log += [setqflist([], "r", g:what), getqflist(#{title: 1})]|au! BufReadPost,FileType',
  'let &quickfixtextfunc = \'{d->[{},"b"]}\'|Xopen|let g:log += [getline(1, "$")]|set quickfixtextfunc=', 'let &quickfixtextfunc = \'{d->["a\\nb",1.5]}\'|Xopen|let g:log += [getline(1, "$")]|set quickfixtextfunc=',
  'edit f2|enew|Xvimgrep /a/ f2 f1', 'badd f1|Xvimgrep /a/ f1 f2|let g:log += [len(getbufinfo())]', 'hide Xvimgrep /a/ f1 f2|let g:log += [getbufinfo()->map("v:val.loaded")]', 'set bufhidden=wipe|Xvimgrep /a/ f1 f2',
  'exe "au BufReadPost f1 lcd doc"|Xvimgrep /a/ f1|let g:log += [getcwd() =~ "doc$", haslocaldir()]|au! BufReadPost', 'let @/ = "a"|Xvimgrep // f1', 'Xvimgrep /a f1', 'Xvimgrep ab: f1', 'Xvimgrep /aB/fg f1',
  'call writefile([("w")->repeat(1020) .. "zebra", "a\\nzebra", "zebra  \\t"], "doc/y.txt", "b")|Xhelpgrep zebra', 'Xhelpgrep',
  'Xvimgrep /a/ f1 f2', 'Xvimgrep /a/gj f1 f2', '2Xvimgrep /a/ f1 f2', 'Xvimgrepadd /b/ f1', 'Xvimgrep /zzz/ f1', 'Xvimgrep /a/', 'Xvimgrep a f1', 'Xvimgrep /a/ missing', 'Xvimgrep /\\(/ f1',
  'Xmake errors', 'Xmake! errors', 'Xgrep errors', 'Xgrepadd errors', 'set grepprg=internal|Xgrep /a/ f1',
  'Xhelpgrep zebra', 'Xhelpgrep nosuchword', 'Xhelpgrep zebra@en',
  'Xlist', 'Xlist!', 'Xlist 2', 'Xlist 1,3', 'Xlist +1', 'Xlist x', 'Xlist! -2,-1', 'edit ./plain|Xlist|echomsg expand("%")',
  'Xopen', 'Xopen 3', 'Xopen|Xclose', 'Xopen|Xbottom', 'Xbottom', 'Xclose', 'Xwindow', 'Xopen|Xgetexpr []|Xwindow', 'vertical Xopen',
  'Xolder', '2Xolder', '9Xolder', 'Xnewer', 'Xolder|Xnewer', 'Xhistory', '2Xhistory', '9Xhistory', '0Xhistory',
  'XX', 'XX 2', 'XX 99', 'Xfirst', 'Xrewind', 'Xlast', '2Xfirst', 'Xnext', '2Xnext', '99Xnext', 'Xprevious', 'Xlast|Xprevious', 'XNext', 'Xnfile', 'Xpfile', 'XNfile', 'Xlast|Xnext', 'Xlast|Xpfile',
  'Xdo let g:log += [line(".")]', 'Xfdo let g:log += [line(".")]', '2,3Xdo let g:log += [line(".")]', '2Xfdo let g:log += [line(".")]',
  'Xfirst|Xbelow', 'Xfirst|Xabove', 'Xfirst|2Xbelow', 'Xfirst|0Xbelow', 'Xfirst|Xafter', 'Xfirst|Xbefore', 'Xlast|Xabove', 'Xbelow', 'enew|Xafter',
  '0Xdo let g:log += [line(".")]', '0Xfdo let g:log += [line(".")]', '9Xdo let g:log += [line(".")]', '0Xnext', '0Xnfile', '0XX', '0Xfirst', '0Xolder',
  'call nvim_cmd(#{cmd: "Xnext", range: [0]}, {})', 'call nvim_cmd(#{cmd: "Xnext", range: [-1]}, {})', 'call nvim_cmd(#{cmd: "XX", range: [2147483647]}, {})', 'call nvim_cmd(#{cmd: "Xdo", args: ["let g:log += [1]"], range: [-1, 2]}, {})', 'call nvim_cmd(#{cmd: "Xgetexpr", args: ["[\\"a\\"]"]}, {})',
}
local function window_state()
  local wins = {}
  for _, w in ipairs(api.nvim_list_wins()) do
    local b = api.nvim_win_get_buf(w)
    wins[#wins + 1] = { fn.fnamemodify(api.nvim_buf_get_name(b), ':t'), vim.bo[b].buftype, api.nvim_win_get_cursor(w), api.nvim_win_get_height(w), vim.w[w].quickfix_title or '', api.nvim_win_call(w, function() return fn.line '$' end) }
  end
  return { wins, api.nvim_win_get_number(0) }
end
local function lists(local_list)
  local get = local_list and function(what) return fn.getloclist(0, what) end or fn.getqflist
  local all = {}
  for nr = 1, get({ nr = '$' }).nr or 0 do
    local l = get { nr = nr, all = 1 }
    local items = {}
    for _, i in ipairs(l.items or {}) do items[#items + 1] = { i.bufnr > 0 and fn.fnamemodify(fn.bufname(i.bufnr), ':t') or '', i.lnum, i.col, i.text:sub(1, 50), i.valid } end
    all[nr] = { l.title, l.idx, l.changedtick, items }
  end
  return { all, get({ nr = 0 }).nr }
end
for _, kind in ipairs { 'c', 'l' } do
  for loaded = 0, #load do
    for _, line in ipairs(lines) do
      cmd 'silent! only! | silent! %bwipeout! | set grepprg=cat'
      fn.setqflist({}, 'f')
      fn.setloclist(0, {}, 'f')
      cmd 'edit f1'
      local text = line:gsub('XX', kind .. kind):gsub('X', kind)
      if text:find 'vimgrep' then text = text:gsub('cvimgrep', 'vimgrep') end
      text = text:gsub('cmake', 'make'):gsub('cgrep', 'grep'):gsub('chelpgrep', 'helpgrep')
      for i = 1, loaded do pcall(cmd, (load[i]:gsub('X', kind))) end
      vim.g.log, events = {}, {}
      local ok, err = pcall(function() return api.nvim_exec2(text, { output = true }).output end)
      local shown = tostring(err):gsub('/[%w/._-]*/', '')
      out[#out + 1] = vim.inspect({ kind, loaded, text:sub(1, 60), ok, shown, vim.g.log, events, window_state(), lists(kind == 'l') }, { newline = ' ', indent = '' })
    end
  end
end
fn.writefile({ vim.json.encode(out) }, vim.env.OUT)
cmd 'qa!'
"""


def run(binary: Path, home: Path) -> list[str]:
    home.mkdir()
    out = home / "out"
    (home / "t.lua").write_text(LUA, encoding="utf-8")
    done = subprocess.run(
        [str(binary), "--clean", "-n", "--headless", "-S", "t.lua", "-c", "cquit"],
        env=editor_env(binary, home, OUT=str(out)),
        cwd=home, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=240,
    )
    if done.returncode or not out.exists():
        raise SystemExit(f"FAIL {binary} ended with {done.returncode}: {done.stderr[-1500:]}")
    return json.loads(out.read_text(encoding="utf-8"))


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    binary = parser.parse_args().binary.resolve()
    with tempfile.TemporaryDirectory(prefix="quickfix-commands-") as name:
        work = Path(name).resolve()
        got, want = run(binary, work / "rvim"), run(pinned_nvim(), work / "nvim")
    failures = [f"got:  {g[:700]}\n  nvim: {w[:700]}" for g, w in zip(got, want, strict=True) if g != w]
    if failures:
        raise SystemExit("FAIL quickfix_commands_parity\n" + "\n".join(failures[:6]) + f"\n{len(failures)} of {len(got)} failures")
    print(f"PASS quickfix_commands_parity ({len(got)} commands)")


if __name__ == "__main__":
    main()
