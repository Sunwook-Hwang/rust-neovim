#!/usr/bin/env python3
"""Suggestions with the same score, and words matched without regard to case, follow nvim 0.12.6.

nvim compares with the C library's strcasecmp(): on macOS it also folds the bytes of a UTF-8 character,
so a character of two bytes can sort after one of three. The same compare picks the words of a "file:"
item of 'spellsuggest' and of insert completion with 'ignorecase'. usage: spell_suggest_tie_order_parity.py [binary]
"""

import sys

from _same_answers import compare

SCRIPT = r"""
call mkdir('spell')
set rtp^=.
let s:vowels = split('a á à ả ã ạ ă ắ ằ ẳ ẵ ặ â ấ ầ ẩ ẫ ậ e é è ẻ ẽ ẹ ê ế ề ể ễ ệ o ó ò ỏ õ ọ ô ơ ớ ợ u ú ù ủ ũ ụ ư ứ y ý ỳ')
let s:letters = split('b б в д β γ ñ ß ç ž ł ø א ب ก あ ア 한 𝒷 𐐀 Á À Ñ Ž Ḃ Б Γ')
call writefile(map(copy(s:vowels), '"b" . v:val . "n"') + map(copy(s:vowels), '"B" . v:val . "nh"') + ['Ban', 'BAN'], 'vowels')
call writefile(map(copy(s:letters), '"a" . v:val . "ma"') + map(copy(s:letters), 'v:val . "ama"'), 'letters')
for s:name in ['vowels', 'letters']
  exe 'silent mkspell! spell/' . s:name s:name
  exe 'setlocal spell spelllang=' . s:name
  for s:word in ['bxn', 'Bxn', 'BXN', 'bn', 'bnn', 'bxnh', 'bạnn', 'bánn', 'axma', 'xama', 'ama', 'aéma', 'aạma', 'ÁMA', 'AḂMA', 'aÑma']
    for s:method in ['best', 'fast', 'double', '9', 'best,9']
      let &spellsuggest = s:method
      call add(g:o, join([s:name, s:word, s:method, string(spellsuggest(s:word, 100))], ' | '))
    endfor
    call setline(1, s:word)
    exe "silent normal! 1G02z="
    call add(g:o, getline(1))
  endfor
endfor
call writefile(['bán/one', 'bÁn/two', 'BÁN/three', 'bạn/four', 'BẠN/five', 'Ñ/six', 'ñ/seven', 'ab/eight', 'AB/nine', 'ab c/ten', '\xe1/eleven'], 'file')
set spellsuggest=file:file
for s:word in ['bán', 'BÁN', 'bạn', 'Bạn', 'BẠN', 'Ñ', 'ñ', 'ã', 'aB', 'ab c', "\xc1", "\xe1"]
  call add(g:o, join([s:word, string(spellsuggest(s:word, 100))], ' | '))
endfor
set ignorecase complete=. completeopt=menu
for s:infer in ['noinfercase', 'infercase']
  exe 'set' s:infer
  for s:word in ['bá', 'BÁ', 'bạ', 'Bạ', 'BẠ', 'ñ', 'Ñ', 'éa', 'ÉA', 'ag', 'AG', "\xc1", "\xe1", 'ã']
    for s:keys in ["\<C-n>", "\<C-p>", "\<C-x>\<C-l>", "\<C-x>\<C-u>"]
      %delete _
      set completefunc=Words
      call setline(1, ['bán bÁn BÁN bạn BẠN Ñu ñu éa ÉA Agb agB', "\xc1x \xe1y ãz Ãz", ''])
      exe "silent normal! 3GA" . s:word . s:keys . "\<C-r>=Seen()\<CR>\<Esc>"
      call add(g:o, join([s:infer, s:word, strtrans(s:keys), getline(3), string(g:seen)], ' | '))
    endfor
  endfor
endfor
"""
SCRIPT = SCRIPT.replace(
    "set ignorecase complete",
    """func Seen()
  let g:seen = map(complete_info(['items']).items, 'v:val.word')
  return ''
endfunc
func Words(findstart, base)
  return a:findstart ? 0 : split('bán bÁn BÁN bạn BẠN Ñu ñu éa ÉA')
endfunc
set ignorecase complete""",
)

if __name__ == "__main__":
    raise SystemExit(compare(sys.argv, SCRIPT))
