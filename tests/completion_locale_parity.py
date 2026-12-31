#!/usr/bin/env python3
"""The matches of a completion follow the locale, also when it changes while the menu is open.

A match with "icase" is compared with the leader byte by byte, with the case that the C library has for a byte in the
locale of now. rvim keeps which matches missed a shorter leader, so it has to look at them again after `:language ctype`
or `os.setlocale()`. nvim 0.12.6 keeps nothing.
"""

from __future__ import annotations

import sys

from _same_answers import compare

SCRIPT = r"""
set completeopt=menuone,noselect ignorecase hidden
func! Shot(name)
  call add(g:o, string([a:name, v:ctype, pumvisible(), pum_getpos(), map(complete_info(['matches']).matches, 'v:val.word')]))
endfunc
lua << EOF
_G.words = function()
  vim.fn.complete(1, { {word='\xc0ab', icase=1}, {word='\xe0ab', icase=1}, {word='\xe0ac', icase=1} })
  return ''
end
EOF
for how in ['language ctype en_US.ISO8859-1', 'lua os.setlocale("en_US.ISO8859-1", "ctype")', 'language ctype C', '']
  for first in ['C', 'en_US.UTF-8', 'en_US.ISO8859-1']
    exe 'language ctype' first
    call add(g:o, string([how, first]))
    %delete _
    call setline(1, "\xe0")
    call cursor(1, 1)
    call feedkeys("a\<C-r>=v:lua.words()\<CR>\<Cmd>call Shot('open')\<CR>a\<Cmd>call Shot('a')\<CR>\<Cmd>" .. how .. "\<CR>b\<Cmd>call Shot('ab')\<CR>\<BS>\<Cmd>call Shot('back')\<CR>\<C-e>\<Esc>", 'tx')
  endfor
endfor
"""

# A system without the locale gives E197 in both editors.
if __name__ == "__main__":
    sys.exit(compare(sys.argv, SCRIPT, loud=True))
