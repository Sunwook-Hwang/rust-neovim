#!/usr/bin/env python3
"""The C names that public plugins declare with `ffi.cdef` answer as in nvim 0.12.6 (#523).

Found by a search of public Lua code for every name that nvim exports and rvim did not: nvim-hlslens
(vim_regcomp, vim_regexec_multi), nvim-ufo (clearFolding), edgy.nvim (win_setheight_win), indentmini.nvim and
hlchunk.nvim (get_sw_value, get_indent_buf, skipwhite), csvview.nvim (buflist_findnr), nvim-fFHighlight (get_keystroke),
guard.nvim (os_can_exe), smart-pairs (AppendToRedobuff), input-tools.nvim (syn_id2attr), bartender.nvim (getDeepestNesting),
fzf-lsp.nvim and SpaceVim (linetabsize_col), user configurations (runtimepath_default, ui_busy_start, sc_col, utfc_ptr2len,
allbuf_lock, expr_map_lock). The declarations are those of the plugins.

usage: ffi_plugin_names_parity.py <binary>
"""

import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

SCRIPT = r"""
local ffi = require('ffi')
ffi.cdef [[
typedef unsigned char char_u; typedef struct regprog regprog_T; typedef int colnr_T; typedef int32_t linenr_T;
typedef struct { linenr_T lnum; colnr_T col; } lpos_T;
typedef struct { regprog_T *regprog; lpos_T startpos[10]; lpos_T endpos[10]; colnr_T rmm_matchcol; int rmm_ic; colnr_T rmm_maxcol; } regmmatch_T;
typedef struct { int type; char *msg; } Error;
typedef struct window_S win_T; typedef struct file_buffer buf_T;
buf_T *find_buffer_by_handle(int buffer, Error *err); win_T *find_window_by_handle(int window, Error *err);
regprog_T *vim_regcomp(char_u *expr_arg, int re_flags); void vim_regfree(regprog_T *prog); int ignorecase(char_u *pat);
long vim_regexec_multi(regmmatch_T *rmp, win_T *win, buf_T *buf, linenr_T lnum, colnr_T col, void *dummy_ptr, int *timed_out);
void clearFolding(win_T *win); int getDeepestNesting(win_T *wp); void win_setheight_win(int height, win_T *win);
int get_sw_value(buf_T *buf); int get_indent_buf(buf_T *buf, linenr_T lnum); char *skipwhite(const char *p);
void *buflist_findnr(int nr); int get_keystroke(void *events); bool os_can_exe(const char *name, char **abspath, bool use_path);
void AppendToRedobuff(const char *s); void AppendCharToRedobuff(int c); int syn_id2attr(int hl_id);
int linetabsize_col(int startcol, char_u *s); char *runtimepath_default(bool clean_arg); void ui_busy_start(void); void ui_busy_stop(void);
int sc_col; extern int allbuf_lock; extern int expr_map_lock; int utfc_ptr2len(const char *p); void xfree(void *p);
]]
local C, api, fn = ffi.C, vim.api, vim.fn
local f = io.open(vim.env.OUT, 'w')
local function P(name, ...)
  f:write(name, ' ', (vim.inspect({ ... }, { newline = ' ', indent = '' }):gsub('0x%x+', 'PTR')), '\n') f:flush()
end
local function window(id) return C.find_window_by_handle(id or 0, ffi.new('Error')) end
local function buffer(id) return C.find_buffer_by_handle(id or 0, ffi.new('Error')) end
local function text(s) local t = ffi.new('char_u[?]', #s + 1) ffi.copy(t, s) return t end
local function taken(p) if p == nil then return vim.NIL end local s = ffi.string(p) C.xfree(p) return s end

-- nvim-hlslens: positions of a pattern in the lines of a buffer
api.nvim_buf_set_lines(0, 0, -1, true, { 'one two  three', '\tFour 한글 five', '', 'aaa bbb aaa', ('ab'):rep(3000), 'x' })
local function search(pattern, flags, line, col, limit)
  local kept = text(pattern)
  local program = C.vim_regcomp(kept, flags)
  if program == nil then return P('regcomp ' .. pattern:sub(1, 30), 'none', vim.v.errmsg) end
  local m = ffi.new('regmmatch_T')
  m.regprog, m.rmm_ic, m.rmm_maxcol = program, C.ignorecase(kept), 0
  local found, timed_out = {}, ffi.new('int[1]', 7)
  for round = 1, 4 do
    local lines = tonumber(C.vim_regexec_multi(m, window(), buffer(), line, col, limit and ffi.new('uint64_t[1]', limit) or nil, timed_out))
    -- the column of a try without a match says nothing
    found[round] = { lines, m.startpos[0].lnum, m.startpos[0].col, m.endpos[0].lnum, m.endpos[0].col, m.startpos[1].lnum, m.startpos[1].col, m.endpos[1].col, lines > 0 and m.rmm_matchcol, timed_out[0] }
    if lines == 0 then break end
    col = m.endpos[0].lnum == 0 and m.endpos[0].col or 0
    line = line + m.endpos[0].lnum
  end
  P('regex ' .. pattern:sub(1, 30), flags, found)
  C.vim_regfree(m.regprog)
end
for _, ic in ipairs({ false, true }) do
  vim.o.ignorecase, vim.o.smartcase = ic, ic
  for _, pattern in ipairs({ 'o', '\\(t\\)\\(.\\)', 'three\\n\\tF', '한.', 'FOUR', 'four', '\\<\\k\\+\\>', '\\zsb\\+\\ze ', '^$', 'a*', '\\v(a+) b+ \\1', '\\(', '\\%#=1five', '\\%#=2five', '\\%#=5x', '[[:upper:]]',
    '\\(\\(ab\\)*\\)*\\1c', '\\%[thr]ee', '', '\\%V.', '\\%#.', 'x\\%$', '\\_.*', '\\cFOUR', 'e\\@<=\\n', 'a.b' }) do
    for _, flags in ipairs({ 0, 1 }) do search(pattern, flags, 1, 0) search(pattern, flags, 4, 2) end
  end
end
vim.o.ignorecase = false
search('\\(a\\|b\\|ab\\)*c', 1, 5, 0, 1) search('b', 1, 5, 6000) search('b', 1, 6, 0) P('errmsg', vim.v.errmsg)
local m = ffi.new('regmmatch_T') m.regprog = C.vim_regcomp(text('two'), 1)
fn.bufload(fn.bufadd('other')) local other = fn.bufnr('other') api.nvim_buf_set_lines(other, 0, -1, true, { 'one two' })
P('other buffer', tonumber(C.vim_regexec_multi(m, nil, buffer(other), 1, 0, nil, nil)), m.startpos[0].col) C.vim_regfree(m.regprog) C.vim_regfree(nil)

for _, options in ipairs({ 'sw=4 ts=8', 'sw=0 ts=3', 'sw=0 ts=8 vts=2,5', 'sw=0 vts=' }) do
  vim.cmd('setlocal ' .. options)
  P('indent ' .. options, C.get_sw_value(buffer()), C.get_sw_value(buffer(other)), C.get_indent_buf(buffer(), 2), C.get_indent_buf(buffer(other), 1))
  for _, s in ipairs({ '', 'abc', '\tx', 'a\tb\tc', '한글\t', 'e\204\129\t', '\1\2', '\t\t' }) do P('cells ' .. s, C.linetabsize_col(0, text(s)), C.linetabsize_col(3, text(s))) end
end
for _, s in ipairs({ '', ' ', '\t a b', 'a ', '\n x', '\194\160x' }) do P('skipwhite', ffi.string(C.skipwhite(s))) end
for _, s in ipairs({ '', 'a', 'e\204\129x', '한글', '\255', '\195', '👩‍👩‍👧x', '🇰🇷🇰🇷', 'a\204\129\204\130' }) do P('cluster', s, C.utfc_ptr2len(s)) end
P('buflist', C.buflist_findnr(other) == ffi.cast('void *', buffer(other)), C.buflist_findnr(0) == nil, C.buflist_findnr(fn.bufnr('#')) == nil, C.buflist_findnr(99999) == nil, C.buflist_findnr(-3) == nil)

-- folds
api.nvim_buf_set_lines(0, 0, -1, true, vim.split(('x\n'):rep(20), '\n'))
P('nesting', C.getDeepestNesting(window()))
vim.cmd('setlocal fdm=manual fen | 2,9fold | 2,9foldopen | 3,6fold | 4,5fold') P('nesting', C.getDeepestNesting(window()), fn.foldlevel(4))
C.clearFolding(window()) P('cleared', C.getDeepestNesting(window()), fn.foldlevel(4), fn.foldclosed(4))
vim.cmd("setlocal fdm=expr fde=v:lnum%4") P('nesting', C.getDeepestNesting(window()), fn.foldlevel(3))
C.clearFolding(window()) P('cleared', fn.foldlevel(3)) vim.cmd('normal! zx') P('again', fn.foldlevel(3)) vim.cmd('setlocal fdm=manual')

-- window heights
vim.cmd('split | split')
local function heights() return vim.tbl_map(api.nvim_win_get_height, api.nvim_tabpage_list_wins(0)) end
local wins = api.nvim_tabpage_list_wins(0)
local float = api.nvim_open_win(0, false, { relative = 'editor', row = 1, col = 1, width = 9, height = 4 }) wins[#wins + 1] = float
for _, height in ipairs({ 3, 0, 12, 99, -5, 1 }) do
  for index, id in ipairs(wins) do C.win_setheight_win(height, window(id)) P('height', height, index, heights()) end
end
vim.cmd('only!')

-- programs
local function program(name, use_path, no_answer)
  local answer = ffi.new('char *[1]')
  local ok = C.os_can_exe(name, not no_answer and answer or nil, use_path)
  P('can_exe ' .. name, use_path, ok, taken(answer[0]))
end
fn.writefile({ 'x' }, 'run') fn.setfperm('run', 'rwxr-xr-x') fn.writefile({ 'x' }, 'data') fn.mkdir('dir')
for _, name in ipairs({ 'sh', '/bin/sh', './run', 'run', './data', 'dir', './dir', 'nope', '/nope', '' }) do program(name, true) program(name, false) program(name, true, true) end

-- redo
api.nvim_buf_set_lines(0, 0, -1, true, { 'a' }) vim.cmd('normal! Ax') C.AppendToRedobuff('yz') C.AppendCharToRedobuff(0x1F600) C.AppendCharToRedobuff(27)
vim.cmd('normal! .') P('redo', api.nvim_get_current_line())
_G.Append = function() C.AppendToRedobuff('yz 한') C.AppendCharToRedobuff(0x1F600) C.AppendCharToRedobuff(65) end
api.nvim_feedkeys(vim.keycode('ox<Cmd>lua Append()<CR>w<Esc>.'), 'xt', false) P('redo', api.nvim_buf_get_lines(0, 0, -1, true))
-- it reads what is typed, not the typeahead, and drops what is behind the first key
for _, keys in ipairs({ 'xy', '<C-A>', '<Up>', '한', '<S-Up>', '<M-x>', '<Esc>', '<C-Space>' }) do api.nvim_input(keys) P('keystroke ' .. keys, C.get_keystroke(nil)) end

api.nvim_set_hl(0, 'Aa', { bold = true }) api.nvim_set_hl(0, 'Bb', { link = 'Aa' })
local function attribute(name) return C.syn_id2attr(fn.hlID(name)) end
P('attributes', attribute('Aa') == attribute('Bb'), attribute('Aa') == attribute('Comment'), C.syn_id2attr(0), C.syn_id2attr(-1), C.syn_id2attr(99999), attribute('Aa') > 0)
local function path(clean) return (taken(C.runtimepath_default(clean)):gsub(vim.pesc(vim.env.VIMRUNTIME), 'RUNTIME'):gsub('[^,]*/lib/r?[nv]+[im]+', 'LIB')) end
P('rtp', path(false), path(true)) vim.env.XDG_CONFIG_DIRS = '/a,b:/c' vim.env.XDG_DATA_HOME = '/d' P('rtp', path(false))
C.ui_busy_start() C.ui_busy_start() C.ui_busy_stop() C.ui_busy_stop()
P('sc_col', C.sc_col) vim.cmd('set columns=60') P('sc_col', C.sc_col) vim.cmd('set noruler noshowcmd ls=0') P('sc_col', C.sc_col)
P('locks', C.allbuf_lock, C.expr_map_lock)
_G.Locks = function() P('in a mapping', C.allbuf_lock, C.expr_map_lock) return 'x' end
vim.cmd([[nnoremap <expr> Q v:lua.Locks()]]) api.nvim_feedkeys('Q', 'xt', false)
f:write('done\n') f:close() vim.cmd('qa!')
"""


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as directory:
        script, out = Path(directory, "t.lua"), Path(directory, "out")
        script.write_text(SCRIPT)
        try:
            subprocess.run(
                [binary, "--headless", "-n", "-i", "NONE", "--clean", "-S", str(script)],
                env=editor_env(binary, directory, OUT=str(out)), cwd=directory, stdin=subprocess.DEVNULL, capture_output=True, timeout=30,
            )
        except subprocess.TimeoutExpired:
            print(f"{binary} hangs")
        text = out.read_text(errors="replace") if out.exists() else ""
        lines = re.sub(re.escape(os.path.realpath(directory)) + "|" + re.escape(directory), "DIR", text).splitlines()
        if lines[-1:] != ["done"]:
            sys.exit(f"FAIL: {binary} stopped after {lines[-1:]}")
        return lines


def main() -> int:
    ours, nvim = run(Path(sys.argv[1]).resolve()), run(Path(pinned_nvim()))
    different = [(a, b) for a, b in zip(ours, nvim) if a != b]
    for a, b in different[:20]:
        print(f"rvim: {a[:400]}\nnvim: {b[:400]}")
    failed = bool(different) or len(ours) != len(nvim)
    print(f"FAIL: {len(different)} lines differ" if failed else f"PASS: {len(ours)} lines")
    return failed


if __name__ == "__main__":
    sys.exit(main())
