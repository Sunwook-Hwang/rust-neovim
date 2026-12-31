#!/usr/bin/env python3
""":mkspell writes the bytes nvim 0.12.6 writes, the same ones on every run.

The COMMON words and the affixes come from tables that nvim goes through in the order of its hash
table. Only the time in the SUGFILE section (id 11) may differ. usage: mkspell_word_order_parity.py [binary]
"""

import sys

from _same_answers import compare

SCRIPT = r"""
func Hex(name)
  " <sectionID 11> <flags> <length 8> <time>
  return substitute(string(readblob(a:name))[2:], '\c\.', '', 'g')->substitute('\c0B0000000008\zs\x\{16}', repeat('t', 16), '')
endfunc
func Make(name, affixes, words, ...)
  call writefile(['SET UTF-8'] + a:affixes, a:name . '.aff')
  call writefile([len(a:words)] + a:words, a:name . '.dic')
  for s:round in range(3)
    let l:said = execute('silent! mkspell! ' . join(a:000) . ' ' . a:name . ' ' . a:name)
    let l:hex = Hex(glob(a:name . '.*.spl'))
    call add(g:o, join([a:name, sha256(l:hex), l:hex[:1500], substitute(l:said, '\n', ' ', 'g')], ' | '))
  endfor
endfunc
func Common(count)
  return map(range(a:count), '(v:val % 3 ? "w" : "é") . (v:val * 7919 % 1000) . nr2char(97 + v:val % 26)')
endfunc
call Make('few', ['COMMON the a an of it to we be'], ['of'])
for s:n in [1, 2, 9, 10, 11, 14, 15, 16, 17, 42, 43, 44, 63, 64, 170, 171, 172, 700, 999, 1500]
  call Make('n' . s:n, map(range(0, s:n - 1, 20), '"COMMON " . join(Common(s:n)[v:val : v:val + 19])'), ['of', 'it'])
endfor
call Make('twice', ['COMMON the The THE the', 'COMMON a the'], ['the'])
let s:affixes = []
for s:i in range(40)
  let s:kind = s:i % 3 ? 'SFX' : 'PFX'
  let s:flag = nr2char(65 + s:i)
  if s:flag =~ '[/\\]'
    continue
  endif
  let s:affixes += [s:kind . ' ' . s:flag . ' Y 2', s:kind . ' ' . s:flag . ' 0 x' . s:i . ' .', s:kind . ' ' . s:flag . ' 0 y' . (s:i / 4) . ' [a-m]']
endfor
let s:words = ['walk/ABCDEFGH', 'talk/HGFEDCBA', 'jump/IJKLMNOP', 'Paris/QRSTUVWX', 'été/AXBYCZ', 'NATO/abcdef']
call Make('affix', s:affixes, s:words)
call Make('postpone', ['PFXPOSTPONE'] + s:affixes, s:words)
call Make('sound', ['COMMON one two three four', 'SAL A B', 'SAL PH F'] + s:affixes, s:words)
call Make('sofo', ['COMMON one two three four', 'SOFOFROM abcdefgh', 'SOFOTO   bbctefgh', 'REP 2', 'REP f ph', 'REP ph f', 'MAP 1', 'MAP aáà'], ['babe', 'cafe'])
call Make('compound', ['COMMON one two', 'COMPOUNDFLAG c', 'COMPOUNDRULE ab*', 'NOBREAK'] + s:affixes, ['foo/ab', 'bar/bc', 'baz/abcABC'])
call Make('ascii', ['COMMON één two drie'], ['of'], '-ascii')
"""

if __name__ == "__main__":
    raise SystemExit(compare(sys.argv, SCRIPT, runs=2))
