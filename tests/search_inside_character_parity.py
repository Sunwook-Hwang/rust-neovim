#!/usr/bin/env python3
"""A match that starts inside of a character of several code points does not hold the cursor.

`n` goes on behind the whole character that the cursor is on: lam with alef under 'arabicshape', a letter
with a combining mark, joined emoji. searchcount() makes rvim keep the places of all matches, and `n`,
`N`, counts, offsets and search() then take them from there: they must go where the search itself goes, from
every column, with 'cpoptions' c and without, and from virtual columns. Compared with nvim 0.12.6.
"""

from __future__ import annotations

import sys

from _same_answers import compare

SCRIPT = r"""
call setline(1, ["\u0633\u0644\u0627\u0645 \u0627\u0628 \u0644\u0627\u0644\u0627", "e\u0301e\u0301 x e\u0301", "\U1f469\u200d\U1f469\u200d\U1f467 \U1f469",
      \ '', "aaa\tab aba", "\ud55c\uae00 \ud55c", "a\u0301\u0300a\u0301", 'aXbxa'])
let s:patterns = ["\u0627", "\u0644", "\u0644\u0627", 'e', "\u0301", "e\u0301", "\U1f469", "\U1f467", "\u200d", 'a', 'aa', 'ab*', 'x*', "\ud55c", 'x']
func! Place()
  let at = getcurpos()
  return at[1:3]
endfunc
for s:setting in ['set arabicshape', 'set noarabicshape', 'set cpoptions-=c', 'set virtualedit=all', 'set virtualedit=all nowrapscan ignorecase']
  set arabicshape& cpoptions& virtualedit& wrapscan& ignorecase&
  execute s:setting
  for s:pattern in s:patterns
    for s:kept in [0, 1]
      let @/ = s:pattern
      for s:line in range(1, line('$'))
        for s:col in range(1, col([s:line, '$']) + 1, 2)
          let s:row = [s:setting, s:pattern, s:kept, s:line, s:col]
          for s:way in ['n', 'N', '2n', '3N', "//e\<CR>", "??s-1\<CR>", 'S', 'Sb', 'Sc', 'Sbc', 'V']
            if s:way ==# 'V' && &virtualedit !=# 'all'
              continue
            endif
            call cursor(1, 1)
            if s:kept
              call searchcount({'recompute': 1, 'maxcount': 0, 'timeout': 0})
            else
              " Another search in between: nothing is kept of this one.
              call search('nothing of the kind', 'nw')
            endif
            call cursor(s:line, s:col, s:way ==# 'V' ? 2 : 0)
            let v:errmsg = ''
            if s:way =~# '^S'
              call add(s:row, search(s:pattern, s:way[1:]))
            else
              silent! execute 'normal!' (s:way ==# 'V' ? 'N' : s:way)
            endif
            call add(s:row, [Place(), v:errmsg])
          endfor
          call add(g:o, string(s:row))
        endfor
      endfor
    endfor
  endfor
endfor
"""

if __name__ == "__main__":
    raise SystemExit(compare(sys.argv, SCRIPT))
