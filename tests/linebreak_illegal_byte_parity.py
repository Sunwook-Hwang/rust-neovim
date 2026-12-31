#!/usr/bin/env python3
"""'linebreak' breaks a line where nvim 0.12.6 does when a word holds illegal or overlong UTF-8.

The width of the word after a break is counted from byte to byte: composing characters after an illegal byte
are cells of their own there, unlike on the screen. usage: linebreak_illegal_byte_parity.py [binary]
"""

import sys

from _same_answers import compare

SCRIPT = r"""
set nomore columns=30 lines=20 noruler laststatus=0
let s:parts = ["\xe3\u0301", "\xe3", "\xe3\xcc", "\xc0\x80", "\xc0\x80\u0301", "\u0301", "a\u0301", "\xe3\u0301\u0302", "\xff\u200d\U1f600", "\u200d", "\U1f600\ufe0f", "☺\ufe0f", "\xe3\ufe0f", "한", "\xed\u1161", "\u1100\u1161", "\xc1\xbf", "\xf5\u0301\xf5\u0301", "\U1f1e6\U1f1e7", "\xf0\x9f\u0301", "\x01\u0301"]
func Show(what, text)
  call setline(1, [a:text, a:text])
  redraw!
  let l:rows = map(range(1, 8), {_, r -> join(map(range(1, 30), {_, c -> screenstring(r, c)}), '')})
  let l:places = map(range(1, strlen(a:text), 3), 'screenpos(0, 1, v:val)')->map('[v:val.row, v:val.col]')
  call add(g:o, string([a:what, str2list(a:text), l:rows, l:places, virtcol([1, '$']), winheight(0), line('w$')]))
endfunc
for s:options in ['lbr', 'lbr noemoji', 'lbr ambw=double', 'lbr bri', 'lbr list', 'lbr rl', 'lbr nu', 'lbr sbr=>>', 'lbr dy=uhex', 'lbr nowrap', 'lbr brk=x.', 'nolbr']
  set all& | set nomore columns=30 lines=20 noruler laststatus=0 noswapfile
  exe 'set' s:options
  for s:part in s:parts
    for s:fill in [6, 9, 11, 12, 13, 14, 15, 17]
      call Show(s:options, 'ab.xxx' . repeat(s:part, 2) . repeat('y', s:fill) . 'z.w ' . s:part . ' end')
      if s:fill % 3 == 0
        call Show(s:options, '  ab ' . s:part . repeat('y', s:fill) . s:part . "\tz " . repeat(s:part, 4) . repeat('y', s:fill))
      endif
    endfor
  endfor
endfor
"""

if __name__ == "__main__":
    raise SystemExit(compare(sys.argv, SCRIPT))
