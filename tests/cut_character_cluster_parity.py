#!/usr/bin/env python3
# mode: positional-binary (binary under test is argv[1])
r"""Every place that measures a character with its composing ones counts the bytes and cells that nvim 0.12.6 counts.

nvim has three ways. utfc_ptr2len() reads to the NUL: a cut character at the end is its first byte, which can belong to
the character before it. utfc_ptr2len_len() has a limit: a character cut by it belongs to nothing. utfc_next(), which
the columns of a window go by, steps over all bytes that the lead byte of a joined character promises. They differ only
where a text is not valid UTF-8 (#865, #815, #816). usage: cut_character_cluster_parity.py [binary]
"""

import itertools
import random
import sys
from pathlib import Path

import _ui_screen
from _same_answers import DEFAULT, _answers, compare

SIGN = "\u0600".encode()  # belongs to whatever comes behind it, also to a broken byte
PARTS = [b"a", b" ", b"\t", "\u0301".encode(), SIGN, "\uac00".encode(), "\u1100".encode(), "\U0001f468\u200d".encode(),
         "\U0001f469".encode(), "\U0001f1f0".encode(), "\u0644".encode(), "\u0627".encode(), "\u2764\ufe0f".encode(),
         b"\xcc", b"\xe0\xa0", b"\xe1", b"\xf0\x9f\x98", b"\xf0", b"\xcc\xe0", b"\x80", b"\xa9", b"\xff", b"\xc0\x80", b"\xc1\xa1"]
LENGTHS = {**dict.fromkeys(range(0xC0, 0xE0), 2), **dict.fromkeys(range(0xE0, 0xF0), 3), **dict.fromkeys(range(0xF0, 0xF8), 4)}


def has_end(text: bytes) -> bool:
    """Whether utfc_next() of nvim stops at the end of `text`. Else it reads what is behind the NUL by chance."""
    at = text.find(SIGN)
    while at >= 0:
        lead = at + len(SIGN)
        if lead < len(text) and lead + LENGTHS.get(text[lead], 1) > len(text):
            return False
        at = text.find(SIGN, lead)
    return True


def quoted(text: bytes) -> str:
    return '"' + "".join(f"\\x{byte:02x}" for byte in text) + '"'


def texts() -> list[bytes]:
    chosen = random.Random(865)
    short = [b"".join(parts) for count in (1, 2) for parts in itertools.product(PARTS, repeat=count)]
    signs = [SIGN + b"".join(parts) for parts in itertools.product(PARTS, repeat=2)]
    long = [b"".join(chosen.choices(PARTS, k=chosen.choice((3, 4)))) for _ in range(2500)]
    return list(dict.fromkeys(short + signs + long))


MEASURE = r"""
let s:line = 0
func Measure(text, whole)
  let t = a:text
  let r = [strwidth(t), strchars(t), strchars(t, 1), strcharlen(t), strtrans(t), len(split(t, '\zs')), byteidx(t, 1), byteidx(t, 2), byteidxcomp(t, 2)]
  let r += [charidx(t, 3), charidx(t, 4, 1), utf16idx(t, 4), strcharpart(t, 1, 1), strcharpart(t, 0, 2, 1), slice(t, 1), slice(t, 0, -1), t[0:2]]
  let r += [printf('%.2S|%.7S|%60S|%-60S|%.3s', t, t, t, t, t), substitute(t, '.', 'x', 'g'), matchstr(t, '^.'), matchend(t, '..'), match(t, '.', 0, 2), strgetchar(t, 1)]
  let r += [reverse(t), tr(t, 'a', 'b'), toupper(t), nvim_strwidth(t), fnameescape(t), shellescape(t), trim(t), str2list(t), keytrans(t), charclass(t), screenstring(1, 1)]
  let r += [matchfuzzy([t], 'a'), matchfuzzypos([t . 'a'], 'a'), nvim_eval_statusline(t . t, #{maxwidth: 200}), nvim_eval_statusline(t . t, #{maxwidth: 3}).width, nvim_replace_termcodes(t, v:true, v:true, v:true)]
  if a:whole
    call add(r, strdisplaywidth(t))
    call add(r, strdisplaywidth(t, 3))
  endif
  call add(g:o, string(r))
endfunc
"""

COLUMNS = r"""
func Columns(text, whole)
  let r = []
  call setline(1, a:text)
  for s:set in ['nolist', 'list', 'list listchars=eol:$,tab:>-,nbsp:+', 'nolist linebreak showbreak=>>', 'nolist emoji&']
    exe 'setlocal' s:set
    call add(r, [virtcol('$'), virtcol([1, '$'], 1)])
    for c in range(1, strlen(a:text))
      call add(r, [virtcol([1, c], 1), a:whole ? virtcol2col(0, 1, c) : 0])
      call cursor(1, c)
      call add(r, [col('.'), charcol('.'), virtcol('.')])
    endfor
  endfor
  setlocal nolist nolinebreak showbreak= listchars&
  call add(g:o, strtrans(a:text) . string(r))
endfunc
"""

KEYS = ["$", "$h", "$hh", "0l", "0ll", "0x", "$x", "$hx", "$rZ", "0rZ", "0R!!", "0~", "$~", "3~", "0gUU", "gJ", "J", "$aX", "A\b", "A\b\b", "A\x17",
        "0ylp", "0ylP", "$ylp", "0vly", "0vlly", "$vhd", "0v$y", "0\x16jld", "0\x16jlly", "0l\x16jIX", "0\x16jlAX", "0\x16jlrZ", "0l\x16jy2lp", "$\x16jhyP",
        "jk", "$jk", "j$k", "0lj", "2|", "3|", "4|i-", "0fa", "0ta", "$Fa", "$Ta", "g_", "gm", "gM", "ga", "g8", "w", "e", "$b", "$ge", "viw", "0dw", "0cwX",
        "0i\t", "$i\t", "0i\x0e", ">>", "0li\x0f$Y", "A\x05", "0i\x19", "g??", "$gelD", "*", ":s/./x/g\r", ":s/.$/x/\r", ":s/\\%2c./x/\r", ":s/\\%V./y/e\r",
        ":s/./&&/2\r", ":call search('.', 'e')\r", ":call search('.$')\r", ":retab! 4\r", ":center 20\r", ":left 3\r", ":normal! gqq\r", ":sort /./\r", "yypVkJ"]

EDIT = r"""
func Edit(text)
  for s:key in g:keys
    silent %delete _
    call setline(1, [a:text, 'xyzuvwabc', a:text . 'aa'])
    let @" = 'r'
    call cursor(1, 1)
    let v:errmsg = ''
    silent! call feedkeys(s:key . "\<Esc>", 'xtn')
    call add(g:o, strtrans(a:text . ' ' . s:key) . string([getpos('.'), virtcol('.'), getline(1, '$'), getreg('"', 1, 1), getregtype('"'), v:errmsg]))
  endfor
endfunc
"""


def script() -> str:
    lines = [MEASURE, COLUMNS, EDIT]
    lines.append("let g:keys = [" + ", ".join(quoted(key.encode()) for key in KEYS) + "]")
    every = texts()
    lines += [f"call Measure({quoted(text)}, {int(has_end(text))})" for text in every]
    whole = [text for text in every if has_end(text)]
    lines += [f"call Columns({quoted(text)}, {int(has_end(text))})" for text in every[:1200]]
    edited = [text for text in whole if len(text) > 2 and any(byte >= 0x80 for byte in text)]
    chosen = random.Random(1040).sample(edited, 160)
    lines += [f"call Edit({quoted(text)})" for text in chosen]
    return "\n".join(lines)


SETUP = "vim.o.termguicolors = true; vim.o.cmdheight = 3; vim.o.shortmess = vim.o.shortmess .. 'I'; vim.o.more = false"

# What a text looks like in every part of the screen; only the parts of a window ask utfc_next().
SHOW = r"""
local what, hex = unpack(...)
local text = hex:gsub('..', function(byte) return string.char(tonumber(byte, 16)) end)
local api, fn = vim.api, vim.fn
vim.cmd('stopinsert | silent! only! | enew! | set statusline& tabline& showtabline& | echo ""')
vim.cmd('setlocal nolist wrap nolinebreak listchars& conceallevel=0 statuscolumn= foldmethod=manual')
fn.clearmatches()
local ns = api.nvim_create_namespace('t')
local function mark(opts) api.nvim_buf_set_extmark(0, ns, 0, 1, opts) end
local chunks = { { text, 'ErrorMsg' }, { 'z' } }
api.nvim_buf_set_lines(0, 0, -1, true, { 'abcdef', 'second' })
local shown = {
  line = function() fn.setline(1, { text, 'x' .. text }) end,
  list = function() vim.cmd('setlocal list listchars=eol:$,tab:>-,trail:.'); fn.setline(1, { text, text .. ' ' }) end,
  narrow = function() vim.cmd('rightbelow vsplit | wincmd h | vertical resize 7'); fn.setline(1, { 'abcd' .. text .. text, text }) end,
  scrolled = function() vim.cmd('setlocal nowrap'); fn.setline(1, { text .. text .. 'abc', text }); vim.cmd('normal! 2zl') end,
  conceal = function() fn.setline(1, { 'a' .. text .. 'b' }); vim.cmd('setlocal conceallevel=2 | syntax match C /b/ conceal cchar=é') end,
  match = function() fn.setline(1, { 'a' .. text .. 'b' }); fn.matchadd('ErrorMsg', '.b') end,
  inline = function() mark { virt_text = chunks, virt_text_pos = 'inline' } end,
  overlay = function() mark { virt_text = chunks, virt_text_pos = 'overlay' } end,
  eol = function() mark { virt_text = chunks } end,
  right = function() mark { virt_text = chunks, virt_text_pos = 'right_align' } end,
  lines = function() mark { virt_lines = { chunks } } end,
  title = function() api.nvim_open_win(0, false, { relative = 'editor', row = 2, col = 2, width = 12, height = 1, border = 'single', title = text, footer = chunks }) end,
  status = function() vim.o.statusline = text:gsub('%%', '%%%%') .. '%=' .. 'r' end,
  status_cut = function() vim.o.statusline = ('s'):rep(34) .. text .. '%<' .. text .. text end,
  tabs = function() vim.o.showtabline = 2; vim.o.tabline = '%#ErrorMsg#' .. text .. '|' end,
  column = function() vim.wo.statuscolumn = text .. '|' end,
  fold = function() vim.g.shown = text; vim.cmd('setlocal foldtext=g:shown | 1,2fold') end,
  echo = function() api.nvim_echo({ { text }, { '|' .. text, 'ErrorMsg' } }, false, {}) end,
  echomsg = function() vim.g.t = text; vim.cmd('echomsg g:t') end,
  echo_long = function() api.nvim_echo({ { ('m'):rep(38) .. text .. text } }, false, {}) end,
  menu = function()
    api.nvim_feedkeys(vim.keycode('i<C-r>=complete(1, [#{word: g:t, abbr: g:t, menu: g:t}, "other"])[-1]<CR>'), 'n', false)
    vim.g.t = text
  end,
}
shown[what]()
if what == 'menu' then
  vim.g.shot = {}
  api.nvim_feedkeys(vim.keycode('<C-r>=execute("redraw")[-1]<CR><C-r>=execute("let g:shot = map(range(1, 6), {_, r -> join(map(range(1, 40), {_, c -> screenstring(r, c)}), \\"\\")})")[-1]<CR><Esc>'), 'xn', false)
end
if what:sub(1, 4) ~= 'echo' then vim.cmd('redraw!') end
return { what == 'menu' and vim.g.shot or 0, fn.screenpos(0, 1, 2).col, fn.winline() }
"""
WHOLE_LINE = ["line", "list", "narrow", "scrolled", "conceal", "match"]
OTHER = ["inline", "overlay", "eol", "right", "lines", "title", "status", "status_cut", "tabs", "column", "fold", "echo", "echomsg", "echo_long", "menu"]


def screens() -> list:
    chosen = random.Random(1041)
    every = [text for text in texts() if b"\t" not in text]
    cases = []
    for what in WHOLE_LINE + OTHER:
        # 'narrow' and others put the text twice: its end is then no end.
        usable = [text for text in every if what not in WHOLE_LINE or has_end(text) and has_end(text + text)]
        cases += [[what, text.hex()] for text in chosen.sample(usable, 60)]
        cases += [[what, (SIGN + cut).hex()] for cut in (b"\xe0\xa0", b"\xcc", b"\xf0\x9f") if what not in WHOLE_LINE]
    return cases


# nvim goes on behind the end of these (see has_end()). Here the text ends: one cell, and no column behind the sign.
CUT = [SIGN + cut for cut in (b"\xcc", b"\xe0\xa0", b"\xe1", b"\xf0\x9f\x98", b"\xf0")]


def cut_at_the_end(editor: Path) -> int:
    lines = [f"call setline(1, {quoted(text)}) | call add(g:o, string([strdisplaywidth({quoted(text)}), virtcol('$')]))" for text in CUT]
    answers = _answers(editor, "\n".join(lines), 1)[1:]
    wrong = [(text, answer) for text, answer in zip(CUT, answers, strict=True) if answer != "[1, 1]"]
    for text, answer in wrong:
        print(f"FAIL: {text!r} has the width and the end column {answer}, not [1, 1]")
    return int(bool(wrong))


if __name__ == "__main__":
    failed = compare(sys.argv, script(), seconds=200)
    cases = screens()
    editor = Path(sys.argv[1] if len(sys.argv) > 1 else DEFAULT).resolve()
    failed |= cut_at_the_end(editor)
    _ui_screen.report(_ui_screen.compare(editor, (40, 12), SETUP, SHOW, cases), len(cases))
    raise SystemExit(failed)
