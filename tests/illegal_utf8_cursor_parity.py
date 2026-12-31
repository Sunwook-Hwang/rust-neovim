#!/usr/bin/env python3
"""Commands on a line with overlong and illegal UTF-8 end where they end in nvim 0.12.6.

An overlong NUL (C0 80, as a file read with ++bad=keep has it) decodes to character 0 but does not end the line: commands
that test the byte go over it, those that test the character stop. usage: illegal_utf8_cursor_parity.py [binary]
"""

import sys

from _same_answers import compare

SCRIPT = r"""
let s:lines = ["\x5A\xC0\x80\x62", "\xC0\x80", "\x62\xC0\x80", "\xC0\x80\x62\xC0\x80", "\x20\x62\xC0\x80\xC0\x80\x20\x62", "\x5A\xC0\x80\x09\x62", "\x62\xE1\x62", "\x62\xC1\xBF\x62", "\x28\xC0\x80\x29\xC0\x80", "\xE0\x80\x80\x62", "\x61\xCC\x81\xC0\x80\x62", "\x61\xC0\x80\xCC\x81\x62"]
let s:keys = ['aX', 'iX', 'AX', 'IX', 'x', 'X', 'rX', 'RXY', 's!', 'cl!', 'cw!', 'cwXY', 'dw', 'de', 'db', 'yl', 'ylp', 'ylP', 'vy', 'vly', 'vlly', 'vhy', 'v$y', 'vey', 'vwy', 'vd', 'vld', 'viwd', 'vawd', 'v~', '~', '3~', '9~', '2gUl', 'v3l~', 'g~l', 'g~w', 'gUl', 'l', 'h', '2l', '9l', 'w', 'e', 'b', 'ge', '$', '0', 'g_', 'gm', 'gM', '|', '3|', 'D', 'C!', 'dl', 'd2l', 'dh', 'diw', 'daw', 'ciw!', 'ylgp', 'ylgP', 'ga', 'g8', 'J', 'gJ', 'p', 'P', 'gp', "\<C-v>jd", "\<C-v>ljy", "\<C-v>jAX", "\<C-v>jIX", "\<C-v>lrX", "v\<Esc>a!", "aX\<Left>Y", "aX\<Right>Y", "a\<C-o>lY", "a\<BS>Z", "a\<Del>Z", "a\<C-w>Z", "a\<C-u>Z", "a\<C-e>\<C-y>", "a\<CR>Z", "a\<Tab>Z", "i\<C-o>xZ", "i\<Del>", "i\<Right>Z", "R\<Right>Z", "Rab\<BS>\<BS>", "a\<C-g>uZ", 'dawP', 'vapd', 'fb', 'tb', 'Fb', 'Tb', '%', 'dib', 'yiwP', "\<Space>", "\<BS>", '*', '#', 'gqq', 'gww', '>>', '==', 'gi!', '.', 'xu', 'xp', 'Xp', 'vp', 'vlp', 'vr!', 'vJ', 'vgvy', "v\<C-g>!", 'gh!', "g\<C-h>!", 'yyp', 'mavh`ay', 'qqlq@q']
func One(line, key, column, settings)
  %delete _
  call setline(1, [a:line, a:line, 'abc'])
  let @" = 'reg'
  let v:errmsg = ''
  call cursor(1, a:column)
  let l:from = getpos('.')
  exe "silent! normal! " . a:key . "\<Esc>"
  let l:line = [a:settings, a:line, a:column, strtrans(a:key), l:from, getpos('.'), virtcol('.'), getline(1, '$'), getreg('"', 1, 1), getregtype('"'), v:errmsg]
  call add(g:o, string(l:line))
endfunc
for s:settings in ['', 've=all', 've=onemore', 'sel=exclusive', 've=block sel=old', 'ww=h,l,<,>,b,s,~', 'list', 'noshowcmd fdm=manual com= tw=5']
  if s:settings != ''
    exe 'set' s:settings
  endif
  for s:line in s:settings == '' ? s:lines : s:lines[:1]
    for s:column in s:settings == '' ? range(1, strlen(s:line)) : [1, 2, 3]
      for s:key in s:keys
        call One(s:line, s:key, s:column, s:settings)
      endfor
    endfor
  endfor
  set ve& sel& ww& list& showcmd& fdm& com& tw&
endfor
"""

if __name__ == "__main__":
    raise SystemExit(compare(sys.argv, SCRIPT))
