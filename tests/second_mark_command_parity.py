#!/usr/bin/env python3
"""Small cases of commands, API errors and the command-line window that differed from nvim 0.12.6.

- A mark after a finished address (`:'<,'>'<,'>g/x/d`): nvim finds the command, but the text of the
  command begins with the mark, so a command that looks at its first letter sees neither.
- An API error prints a name up to its first NUL and goes on after it.
- An autocommand that wipes out buffers while the command-line window closes: the buffer of that
  window goes too, and no window is left with it.

Usage: second_mark_command_parity.py [rvi-binary]
"""

from __future__ import annotations

import sys
from pathlib import Path

from _autocmd_cases import run_cases
from _nvim_oracle import pinned_nvim, wrong_rows

ROOT = Path(__file__).resolve().parents[1]

SCRIPT = r"""
func! State() abort
  return [getline(1, '$'), getpos('.')[1:3], bufname('%'), winlayout()[0], winnr('$'), &modified, argidx(),
        \ map(getwininfo(), {_, w -> [w.width, w.height, bufname(w.bufnr)]}), v:errmsg]
endfunc
func! Mark(command) abort
  call writefile(['f1', 'f2'], 'f.txt')
  call writefile(['g1', 'g2'], 'g.txt')
  args f.txt g.txt
  silent edit a.txt
  call setline(1, ['#define abc 1', 'abc', 'xab', 'abc d', 'e'])
  2mark <
  3mark >
  2
  try
    let said = execute(a:command)
  catch
    let said = v:exception
  endtry
  return [said, State()]
endfunc
func! Wipe(event, nested, body, keys) abort
  silent edit a.txt
  silent edit b.txt
  let g:count = 0
  call histdel(':')
  exe 'autocmd T' a:event '*' a:nested 'let g:count += 1 | if g:count == 1 |' a:body '| endif'
  call feedkeys(a:keys, 'xt')
  autocmd! T
  let names = map(getbufinfo(), {_, b -> [fnamemodify(b.name, ':t'), b.listed, b.loaded, len(b.windows)]})
  let [before, window] = [bufname('%'), bufname(winbufnr(0))]
  call setline(1, 'after')
  redraw
  return [g:count, names, before, window, State()]
endfunc
func! Case(case) abort
  let [kind, rest] = [a:case[0], a:case[1:]]
  if kind ==# 'mark'
    return Mark(rest[0])
  elseif kind ==# 'wipe'
    return call('Wipe', rest)
  endif
  let said = luaeval('(function(ok, said) return ((type(said) == "table" and vim.inspect(said) or tostring(said)):gsub("at 0x%x+", "at ADDRESS")) end)(pcall(loadstring("return " .. _A)))', rest[0])
  comclear
  return said
endfunc
"""
RANGES = ["'<,'>'<,'>", "1'>", "%'<", "'<'>", "'<,'>", ".'<,'>", "2;3'>", "silent 1'>", "1 '<", "'<,'>:", "", "1,3"]
COMMANDS = ["g/abc/d", "v/abc/d", "g!/abc/d", "global/abc/s//X/", "vglobal/abc/d", "g/nothing/d", "v/./d", "g/abc", "g", "g/\\(/d",
            "g\\/d", "g/abc/normal ix", "s/abc/X/", "s", "&", "~", "d", "p", "=", ">", "j", "sargument", "sargument 1", "sbuffer",
            "sbuffer 1", "buffer 1", "sbnext", "new", "vnew", "vsplit", "isearch /abc/", "dsearch /abc/", "ijump /abc/",
            "djump /abc/", "ilist /abc/", "dlist /abc/", "wnext", "wNext", "wprevious", "wn! f.txt", "nmap gx9 1", "unmap gx",
            "menu", "nmenu", "k x", "mark x", "normal ix", "copy 0", "t.", "move 0", "write! w.txt", "read f.txt", "sfind f.txt",
            "sort", "retab", "center", "put", "yank", "z", "number", "#", "list", "left", "foldopen", "sall", "sview f.txt",
            "sblast", "sbfirst", "sbmodified", "helpgrep zzzz9", "echo 1", "set wrap?"]
EVENTS = ["BufDelete", "BufWipeout", "BufUnload", "BufWinLeave", "WinClosed", "BufLeave", "CmdwinLeave"]
BODIES = ["bwipeout!", "bwipeout! a.txt", "bwipeout! b.txt", "bdelete! b.txt", "bwipeout! a.txt b.txt", "enew!", "new", "tabnew",
          "only!", "buffer! a.txt"]
KEYS = ["q::q\r", "q:\r"]
NAMES = ["a\\0b", "\\0b", "\\0", "", "ab", "A\\0", "é"]
CALLS = ["vim.api.nvim_get_mark('@', {})", "vim.api.nvim_del_mark('@')", "vim.api.nvim_buf_get_mark(0, '@')",
         "vim.api.nvim_buf_set_mark(0, '@', 1, 0, {})", "vim.api.nvim_buf_del_mark(0, '@')", "vim.api.nvim_exec_autocmds('@', {})",
         "vim.api.nvim_exec_autocmds('User', {group = '@'})", "vim.api.nvim_create_autocmd('@', {command = ''})",
         "vim.api.nvim_get_autocmds({event = '@'})", "vim.api.nvim_get_autocmds({group = '@'})",
         "vim.api.nvim_clear_autocmds({group = '@'})", "vim.api.nvim_get_option_value('@', {})",
         "vim.api.nvim_set_option_value('@', 1, {})", "vim.api.nvim_get_option_value('wrap', {scope = '@'})",
         "vim.api.nvim_get_option_info2('@', {})", "vim.api.nvim_create_user_command('@', '', {})",
         "vim.api.nvim_create_user_command('Mine', '', {nargs = '@'})", "vim.api.nvim_create_user_command('Mine', '', {addr = '@'})",
         "vim.api.nvim_create_user_command('Mine', '', {complete = '@'})", "vim.api.nvim_create_user_command('Mine', '', {range = '@'})",
         "vim.api.nvim_del_user_command('@')", "vim.api.nvim_cmd({cmd = '@'}, {})", "vim.api.nvim_cmd({cmd = 'p', reg = '@'}, {})",
         "vim.api.nvim_cmd({cmd = 'p', mods = {split = '@'}}, {})", "vim.api.nvim_put({'x'}, '@', true, true)",
         "vim.api.nvim_buf_set_extmark(0, 1, 0, 0, {virt_text_pos = '@'})",
         "vim.api.nvim_buf_set_extmark(0, 1, 0, 0, {hl_mode = '@'})", "vim.api.nvim_buf_set_extmark(0, 1, 0, 0, {sign_text = '@'})",
         "vim.api.nvim_buf_set_extmark(0, vim.api.nvim_create_namespace('t'), 0, 0, {virt_text_pos = '@'})",
         "vim.api.nvim_buf_set_extmark(0, vim.api.nvim_create_namespace('t'), 0, 0, {hl_mode = '@'})",
         "vim.api.nvim_buf_set_extmark(0, vim.api.nvim_create_namespace('t'), 0, 0, {sign_text = '@'})",
         "vim.api.nvim_buf_set_extmark(0, vim.api.nvim_create_namespace('t'), 0, 0, {virt_lines_overflow = '@'})",
         "vim.api.nvim_buf_get_extmarks(0, vim.api.nvim_create_namespace('t'), 0, -1, {type = '@'})",
         "vim.api.nvim_open_win(0, false, {relative = '@', width = 1, height = 1, row = 0, col = 0})",
         "vim.api.nvim_open_win(0, false, {split = '@'})",
         "vim.api.nvim_open_win(0, false, {relative = 'editor', anchor = '@', width = 1, height = 1, row = 0, col = 0})",
         "vim.api.nvim_open_win(0, false, {relative = 'editor', style = '@', width = 1, height = 1, row = 0, col = 0})",
         "vim.api.nvim_open_win(0, false, {relative = 'editor', border = '@', width = 1, height = 1, row = 0, col = 0})",
         "vim.api.nvim_open_win(0, false, {relative = 'editor', title = 'x', title_pos = '@', border = 'single', width = 1, "
         "height = 1, row = 0, col = 0})",
         "vim.api.nvim_get_context({types = {'@'}})", "vim.api.nvim_get_hl_id_by_name('@')", "vim.api.nvim_set_hl(0, '@', {})",
         "vim.api.nvim_set_hl(0, 'Mine', {fg = '@'})", "vim.api.nvim_get_var('@')", "vim.api.nvim_del_var('@')",
         "vim.api.nvim_del_keymap('@', 'x')", "vim.api.nvim_set_keymap('@', 'x', 'y', {})",
         "vim.api.nvim_set_current_dir('@')", "vim.api.nvim_parse_cmd('@', {})", "vim.api.nvim_eval('@')",
         "vim.api.nvim_call_function('@', {})", "vim.api.nvim_exec2('@', {})", "vim.api.nvim_eval_statusline('x', {fillchar = '@'})",
         "vim.api.nvim_del_augroup_by_name('@')", "vim.api.nvim_input_mouse('@', '', '', 0, 0, 0)",
         "vim.api.nvim_input_mouse('left', '@', '', 0, 0, 0)", "vim.api.nvim_buf_call(0, '@')"]

KNOWN = {"border = '@'": ["single", "none"], "title_pos = '@'": ["left", "right"], "fg = '@'": ["none", "red"],
         "relative = '@'": ["editor"], "split = '@'": ["left"], "anchor = '@'": ["SE"], "style = '@'": ["minimal"],
         "virt_text_pos = '@'": ["overlay"], "hl_mode = '@'": ["blend"], "type = '@'": ["sign"], "types = {'@'}": ["regs"],
         "hl_id_by_name": ["Normal"], "nvim_set_hl(0, '@'": ["Normal"], "mouse('@'": ["move"], "mouse('left', '@'": ["press"]}


def main() -> int:
    rvi = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    if not rvi.is_file():
        print(f"second_mark_command_parity: missing binary {rvi}")
        return 1
    cases = [["mark", place + command] for place in RANGES for command in COMMANDS]
    cases += [["mark", f"call nvim_cmd({{'cmd': '{name}', 'args': ['/abc/d'], 'range': [1, 3], 'bang': v:{bang}}}, {{}})"]
              for name in ("global", "vglobal", "g", "v") for bang in ("true", "false")]
    cases += [["wipe", event, nested, body, keys] for event in EVENTS for nested in ("", "++nested") for body in BODIES for keys in KEYS]
    cases += [["error", call.replace("@", name)] for call in CALLS for name in NAMES]
    # A known name with something after its NUL is that name.
    cases += [["error", call.replace("@", name + end)] for call in CALLS for key, names in KNOWN.items() if key in call for name in names
              for end in ("\\0", "\\0b")]
    want = run_cases(pinned_nvim(), SCRIPT, cases)
    got = run_cases(rvi, SCRIPT, cases)
    failed = 0
    why = "nvim shows the freed buffer of the command-line window, which with glibc ends it or the case"
    for row in wrong_rows("second_mark_command_parity", want, got, why):
        case, right, seen = cases[row], want[row], got[row]
        failed += 1
        if failed <= 20:
            print(f"FAIL {case}\n  nvim {right[:700]}\n  rvim {seen[:700]}")
    ended = sum(text.startswith("ENDED") for text in want)
    print(f"second_mark_command_parity: {len(cases) - failed} of {len(cases)} cases as nvim 0.12.6 ({ended} end nvim)")
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
