#!/usr/bin/env python3
"""The searches through included files give the results of nvim 0.12.6.

`:checkpath`, `:ilist`, `:isearch`, `:ijump`, `:isplit`, `:psearch` and their `:d` forms, CTRL-X CTRL-I
and CTRL-X CTRL-D with a second word, 'include' with `\\zs`, files that include each other, long lines,
CR LF, `searchpair()` with a middle, and the C functions of search.c that take a text or a position.

argv: rvim [nvim]
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, oracle_path, same_directory

FILES = {
    "main.c": b'#include "one.h"\n#include <missing.h>\n#  include   two.h\n#include "one.h"\n#include\n'
    b"#include  @@@ some rest\n#define LOCAL_word 1\nint LOCAL_word = 2; // LOCAL_word again\n"
    b"/* one_word in a comment */ int one_word;\nint tail_word; int tail_word2;\nend_word.\nnext_word more\n\n",
    "one.h": b'#include "two.h"\n#define one_word(a) a \\\n   + 1 \\\n   + 2\nint one_word; /* one_word */\n'
    b"// one_word in a line comment\n * one_word in a block\nint first_word\nsecond_word third_word\n",
    "two.h": b'#include "one.h"\r\n#include "three.h"\r\n#define two_word one_word\r\n'
    + b"x" * 505 + b" one_word_far\r\n" + b"y" * 600 + b" one_word\r\nint one_word;",
    "three.h": b'#include "nowhere/four.h"\n\tone_word_three\n  one_word_tab  )closing\n#define THREE_word\n',
    "zs.txt": b"load one.h now\nload two.h\nload nothing.h here\none_word\n",
}  # fmt: skip

SCRIPT = r"""
local out = {}
local function add(label, value) out[#out + 1] = label .. '\t' .. vim.inspect(value, { newline = '', indent = '' }) end
local function keys(text) vim.api.nvim_feedkeys(vim.api.nvim_replace_termcodes(text, true, false, true), 'xt', false) end
local function lines() return vim.api.nvim_buf_get_lines(0, 0, -1, true) end
local function name() return vim.fn.fnamemodify(vim.api.nvim_buf_get_name(0), ':t') end
local function run(command)
  vim.v.errmsg = ''
  local ok, text = pcall(vim.fn.execute, command, 'silent!')
  return { ok, text, vim.v.errmsg, name(), vim.fn.getpos('.'), vim.fn.winnr('$') }
end
local function fresh(file, at) vim.cmd('silent! pclose! | silent! only! | edit! ' .. file); vim.fn.cursor(at or 1, 1) end
vim.o.more = false
vim.o.hidden = true

for _, option in ipairs({ '', 'set verbose=5', 'set ignorecase smartcase', 'set nomagic', 'set path=' }) do
  for _, file in ipairs({ 'main.c', 'one.h', 'two.h', 'zs.txt' }) do
    fresh(file)
    if file == 'zs.txt' then vim.cmd([[setlocal include=^load\ \\zs\\S\\+]]) end
    vim.cmd(option)
    for _, command in ipairs({ 'checkpath', 'checkpath!' }) do add(option .. file .. command, run(command)) end
    for _, word in ipairs({ 'one_word', 'two_word', '/one_w.*d/', 'LOCAL_WORD', 'no_such', '/x\\(/', 'int', 'THREE_word' }) do
      for _, command in ipairs({ 'ilist ', 'ilist! ', 'dlist ', 'dlist! ', 'isearch ', 'isearch! ', 'isearch 2 ', 'isearch 9 ', 'dsearch ', 'dsearch! 2 ', '3,8ilist ', '2,4dsearch ' }) do
        fresh(file, 8)
        add(option .. file .. command .. word, run(command .. word))
      end
    end
    for _, command in ipairs({ 'ijump one_word', 'ijump! 3 one_word', 'ijump 6 one_word', 'djump two_word', 'djump one_word', 'isplit one_word', 'isplit! 2 one_word', 'dsplit two_word', 'dsplit no_such', 'psearch one_word', 'psearch! 4 one_word', 'psearch no_such' }) do
      fresh(file, 9)
      local got = run(command)
      vim.cmd('silent! wincmd P')
      add(option .. file .. command, { got, name(), vim.fn.getpos('.'), vim.fn.winnr('$'), vim.wo.previewwindow })
    end
    vim.cmd('set verbose& ignorecase& smartcase& magic& path&')
  end
end

fresh('main.c')
for _, option in ipairs({ 'define=', 'include=', [[include=\\(]], [[define=\\(]], 'include=^no', 'comments=' }) do
  vim.cmd('setlocal include< define< comments< | setlocal ' .. option)
  for _, command in ipairs({ 'checkpath!', 'ilist one_word', 'dlist one_word', 'ilist! one_word', 'isearch one_word' }) do add(option .. command, run(command)) end
end
for _, typed in ipairs({ '[i', ']i', '2[i', '[I', ']I', '[d', ']d', '[D', ']D', '[<C-i>', ']<C-i>', '2[<C-i>', '[<C-d>', ']<C-d>', '<C-w>i', '<C-w>d', '<C-w><C-i>' }) do
  for _, at in ipairs({ { 7, 9 }, { 8, 5 }, { 9, 35 }, { 13, 1 } }) do
    fresh('main.c')
    vim.fn.cursor(at)
    vim.v.errmsg = ''
    local text = vim.fn.execute("call feedkeys(\"" .. typed:gsub('<', '\\<') .. "\", 'xt')", 'silent!')
    add(typed .. at[1], { text, vim.v.errmsg, name(), vim.fn.getpos('.'), vim.fn.winnr('$') })
  end
end

for _, option in ipairs({ '', 'set joinspaces', 'set ignorecase infercase', 'set nowrapscan' }) do
  for _, typed in ipairs({
    'one<C-x><C-i>', 'one<C-x><C-i><C-n>', 'one<C-x><C-i><C-n><C-n>', 'one<C-x><C-i><C-p>', 'LOCAL<C-x><C-d>', 'one<C-x><C-d>', 'two<C-x><C-d><C-n>',
    'tail<C-x><C-i><C-x><C-i>', 'end_word<C-x><C-i><C-x><C-i>', 'end<C-x><C-i><C-x><C-i><C-x><C-i>', 'first<C-x><C-i><C-x><C-i>', 'second<C-x><C-i><C-x><C-i><C-x><C-i>',
    'one_word_t<C-x><C-i><C-x><C-i>', 'one_word_th<C-x><C-i><C-x><C-i><C-x><C-i>', 'nothing<C-x><C-i>', 'x<C-x><C-i>', 'ONE<C-x><C-i>', 'tail<C-x><C-l><C-x><C-l>',
  }) do
    fresh('main.c')
    vim.cmd(option)
    vim.v.errmsg = ''
    keys('Go' .. typed .. '<Esc>')
    add(option .. typed, { lines()[#lines()], vim.v.errmsg })
    vim.cmd('set nojoinspaces noignorecase noinfercase wrapscan')
  end
end

vim.cmd('enew! | setlocal include=^#\\\\s*include')
vim.api.nvim_buf_set_lines(0, 0, -1, true, { '#include "one.h"', 'one_word', '', 'one_word' })
for _, command in ipairs({ 'checkpath!', 'ilist one_word', 'ilist! one_word', 'isearch one_word', 'psearch one_word' }) do add('no name ' .. command, run(command)) end

vim.cmd('silent! pclose! | silent! only! | enew!')
vim.api.nvim_buf_set_lines(0, 0, -1, true, { 'if a', '  if b', '  else', '  endif', 'else', '  if c', '  elseif d', '  endif', 'endif', 'If X (a [b {c} d] e) y' })
for line = 1, 10 do
  for _, flags in ipairs({ '', 'b', 'W', 'bW', 'n', 'r', 'm', 'c', 'bc', 'rb', 'nbcW' }) do
    for _, middle in ipairs({ '', 'else', 'else\\%(if\\)\\?' }) do
      vim.fn.cursor(line, 3)
      add('pair' .. line .. flags .. middle, { vim.fn.searchpair('\\<if\\>', middle, '\\<endif\\>', flags), vim.fn.getpos('.'), vim.fn.searchpairpos('\\<if\\>', middle, '\\<endif\\>', flags, 'getline(".") =~ "b"', 9) })
    end
  end
  vim.fn.cursor(line, 1)
  add('search' .. line, { vim.fn.search('e\\(l\\|n\\)', 'p'), vim.fn.searchpos('\\(if\\)\\|\\(else\\)', 'bnpW'), vim.fn.search('if', '', 0, 0, 'line(".") < 6'), vim.fn.getpos('.') })
end

local ffi = require('ffi')
ffi.cdef([[
typedef struct { int lnum; int col; int coladd; } Pos;
bool pat_has_uppercase(char *pat); int ignorecase(char *pat);
Pos *findmatch(void *oap, int initc); Pos *findmatchlimit(void *oap, int initc, int flags, int64_t maxtravel);
void set_last_csearch(int c, char *s, int len); char *last_csearch(void);
void set_last_search_pat(const char *s, int idx, int magic, bool setlast); char *last_search_pat(void);
void save_re_pat(int idx, char *pat, size_t patlen, int magic);
int searchit(void *win, void *buf, Pos *pos, Pos *end_pos, int dir, char *pat, size_t patlen, int count, int options, int pat_use, void *extra);
int do_search(void *oap, int dirc, int search_delim, char *pat, size_t patlen, int count, int options, void *sia);
extern void *curwin; extern void *curbuf;
]])
local C = ffi.C
local function text(value) local copy = ffi.new('char[?]', #value + 1); ffi.copy(copy, value); return copy end
local function pos(p) if p == nil then return 'none' end return { p.lnum, p.col, p.coladd } end
vim.o.ignorecase, vim.o.smartcase = true, true
for _, pattern in ipairs({ '', 'abc', 'aBc', '\\Sab', '\\%Vab', '\\_Xab', 'é', 'É', '한' }) do add('case' .. pattern, { C.pat_has_uppercase(text(pattern)), C.ignorecase(text(pattern)) }) end
vim.o.ignorecase, vim.o.smartcase = false, false
for col = 1, 22 do
  vim.fn.cursor(10, col)
  for _, open in ipairs({ 0, ('('):byte(), ('['):byte(), ('{'):byte(), ('}'):byte() }) do
    add('match' .. col .. open, { pos(C.findmatch(nil, open)), pos(C.findmatchlimit(nil, open, 1, 0)), pos(C.findmatchlimit(nil, open, 2, 3)) })
  end
end
C.set_last_csearch(101, text('e'), 1)
vim.fn.cursor(1, 1)
keys(';')
add('csearch', { ffi.string(C.last_csearch()), vim.fn.getpos('.'), vim.fn.getcharsearch() })
C.set_last_csearch(0, nil, 0)
add('csearch none', vim.fn.getcharsearch())
for _, index in ipairs({ 0, 1 }) do
  C.set_last_search_pat(text('else'), index, 1, true)
  add('last' .. index, { ffi.string(C.last_search_pat()), vim.fn.getreg('/') })
  C.save_re_pat(index, text('endif and more'), 5, 1)
  add('saved' .. index, { ffi.string(C.last_search_pat()), vim.fn.getreg('/') })
end
for _, pattern in ipairs({ 'if', 'else', 'no such', '' }) do
  for _, dir in ipairs({ 1, -1 }) do
    local at, stop = ffi.new('Pos', { 3, 0, 0 }), ffi.new('Pos')
    local found = C.searchit(C.curwin, C.curbuf, at, stop, dir, text(pattern), #pattern, 1, 0, 0, nil)
    add('searchit' .. pattern .. dir, { found, pos(at), pos(stop), C.searchit(nil, C.curbuf, at, nil, dir, text(pattern), #pattern, 2, 0x400, 0, nil), pos(at) })
    vim.fn.cursor(4, 1)
    local delim = dir == 1 and 47 or 63
    add('do_search' .. pattern .. dir, { C.do_search(nil, delim, delim, text(pattern), #pattern, 1, 0, nil), vim.fn.getpos('.'), vim.fn.getreg('/') })
  end
end
C.set_last_search_pat(text(''), 0, 1, true)
add('no pattern', { vim.fn.getreg('/'), C.last_search_pat() == nil })

local f = assert(io.open(vim.env.OUT, 'wb'))
f:write((table.concat(out, '\n'):gsub(vim.pesc(vim.fn.getcwd()), 'CWD')))
f:close()
vim.cmd('qa!')
"""


def run(binary: str) -> list[str]:
    with same_directory() as home:
        for name, text in FILES.items():
            (home / name).write_bytes(text)
        (home / "t.lua").write_text(SCRIPT, encoding="utf-8")
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua", "+cquit"],
            cwd=home, env=editor_env(binary, home, OUT=str(home / "out")), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, errors="replace", timeout=120,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-1500:]}"
        return out.read_text(encoding="utf-8", errors="backslashreplace").split("\n")


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    got, want = run(rvim), run(str(oracle_path()))
    assert len(got) == len(want) > 2000, (len(got), len(want))
    wrong = [(a, b) for a, b in zip(got, want) if a != b]
    for ours, theirs in wrong[:10]:
        print(f"FAIL rvim {ours[:700]!r}\n     nvim {theirs[:700]!r}")
    print(f"searches through included files: {len(want)} results, {len(wrong)} differ")
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())
