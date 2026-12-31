#!/usr/bin/env python3
"""Bytes from 0x80 have the case and the class that the C library gives them in the locale of now.

nvim 0.12.6 asks tolower(), strcasecmp(), isalnum() and islower() in 'diffopt' with "icase", for a second CTRL-R CTRL-W,
in translations of menus, for the marker of `:let =<<`, behind the operators `is` and `isnot`, and for the case of a
file name on the disk. On macOS these know the letters of Latin-1 also in a UTF-8 locale.
"""

from __future__ import annotations

import locale
import sys

from _same_answers import compare

SCRIPT = r"""
set hidden noswapfile
func! Say(name, value)
  call add(g:o, string([v:ctype, a:name, a:value]))
endfunc
func! Tried(command)
  try
    return execute(a:command)
  catch
    return v:exception
  endtry
endfunc
func! Colors(bytes)
  return map(range(1, len(a:bytes)), 'synIDattr(diff_hlID(v:val, 3), "name") .. "/" .. synIDattr(diff_hlID(v:val, 5), "name")')
endfunc
let s:bytes = map(range(0x41, 0x7a) + range(0x80, 0xff), 'eval(printf("\"\\x%02x\"", v:val))')

func! Diffs()
  " Each byte beside the one that its case has in most tables, and beside the next one.
  for step in [0x20, 0x10, 1]
    for flags in ['icase', 'icase,iwhite', 'iwhite']
      %bwipe!
      exe 'set diffopt=internal,filler,inline:simple,' .. flags
      call setline(1, map(copy(s:bytes), '"x " .. v:val .. " y"'))
      diffthis
      vnew
      call setline(1, map(copy(s:bytes), '"x " .. eval(printf("\"\\x%02x\"", xor(char2nr(v:val, 0), step))) .. "  z"'))
      diffthis
      diffupdate
      call Say(['diff', step, flags], Colors(s:bytes))
      wincmd p
      call Say(['diff', step, flags, 'other'], Colors(s:bytes))
      diffoff!
      only!
    endfor
  endfor
  set diffopt&
endfunc

func! Words()
  %bwipe!
  set incsearch ignorecase
  cnoremap <expr> <F2> execute('let g:line = getcmdline()')[1:]
  for [typed, word] in [["\xc0b", "\xe0bcd"], ["\xe0b", "\xc0Bcd"], ["ab\xd0", "AB\xf0c"], ["\xb4a", "\xb8ab"], ["ab", "ABc"], ["abc", "ab"], ["\xc0", "\xe1b"], ['Á', 'あい']]
    call setline(1, word)
    call cursor(1, 1)
    let g:line = ''
    " CTRL-\ e leaves a byte that is no character as it is.
    let g:typed = typed
    call feedkeys("/\<C-\>eg:typed\<CR>\<C-r>\<C-w>\<F2>\<C-c>", 'xt')
    call Say(['word', typed, word], g:line)
  endfor
  set incsearch& ignorecase&
endfunc

func! Menus()
  for [from, name] in [["\xc0b", "\xe0B"], ["\xe0b", "\xc0b"], ["&\xd1b", "\xf1&b"], ["\xb4a", "\xb8a"], ["Ab", "aB"], ["\xd7b", "\xf7b"], ["\xdfb", "\xffb"]]
    menutranslate clear
    exe 'menutranslate' from 'Translated'
    exe 'nmenu T' .. name .. '.x :'
    exe 'nmenu' name .. '.x :'
    call Say(['menu', from, name], map(menu_get('', 'n'), 'v:val.name'))
    nunmenu *
  endfor
  menutranslate clear
endfunc

func! Markers()
  for byte in s:bytes + ['끝', 'é', 'É', 'я', '終']
    call Say(['marker', byte], Tried(['let x =<< ' .. byte, 'text', byte, 'echo x']))
  endfor
endfunc

func! Operators()
  let g:one = 1
  for byte in s:bytes + ['끝', 'é', '_', '#', '?']
    call Say(['is', byte], [Tried('echo g:one is' .. byte .. ' 1'), Tried('echo g:one isnot' .. byte .. ' 1'), Tried('echo g:one is' .. byte)])
    call Say(['lambda', byte], Tried('echo map([1], {_, v -> v is' .. byte .. ' 1})'))
  endfor
endfunc

func! Delimiters()
  for byte in s:bytes
    call setline(1, 'ax')
    call Say(['delimiter', byte], [Tried('s' .. byte .. 'x' .. byte .. 'y' .. byte), getline(1), Tried('g' .. byte .. 'a' .. byte .. 's/a/b/'), getline(1)])
  endfor
endfunc

func! Indents()
  " The key is looked at before it is in the line.
  func! Indent()
    let g:asked += 1
    return -1
  endfunc
  setlocal indentexpr=Indent()
  for [word, key] in [["\xc0", 'à'], ["\xe0", 'À'], ["\xe0", 'á'], ["\xb4", '¸'], ['é', 'é'], ['a', 'A']]
    for flag in ['=~', '=']
      let g:asked = 0
      let &l:indentkeys = '*' .. flag .. word
      call setline(1, word)
      call feedkeys('A' .. key .. "\<Esc>", 'xt')
      call Say(['indent', flag, word, key], [g:asked, getline(1)])
    endfor
  endfor
  setlocal indentexpr& indentkeys&
endfunc

func! Files()
  " Characters whose two cases differ in one byte, which has two cases in some 8-bit tables as well.
  for [there, asked] in [['Ǽx', 'ǽx'], ['Ҽx', 'ҽX'], ['Éx', 'éx'], ['Abc', 'aBC']]
    call writefile(['text'], there)
    exe 'edit' asked
    call Say(['file', there, asked], expand('%:t'))
    %bwipe!
    call delete(there)
  endfor
endfunc

for name in LOCALES
  exe 'language ctype' name
  for Part in [function('Diffs'), function('Words'), function('Menus'), function('Markers'), function('Operators'), function('Delimiters'), function('Files'), function('Indents')]
    call Part()
  endfor
endfor
"""

LOCALES = ["en_US.UTF-8", "C", "en_IE.ISO8859-1", "en_IE.ISO8859-15", "ru_RU.CP1251"]


def _is_there(name: str) -> bool:
    try:
        locale.setlocale(locale.LC_CTYPE, name)
    except locale.Error:
        print(f"SKIP: this system has no locale {name}")
        return False
    return True


if __name__ == "__main__":
    names = [name for name in LOCALES if _is_there(name)]
    sys.exit(compare(sys.argv, SCRIPT.replace("LOCALES", str(names)), loud=True))
