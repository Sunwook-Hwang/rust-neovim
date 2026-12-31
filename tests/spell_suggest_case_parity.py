#!/usr/bin/env python3
"""spellsuggest() and z= give each part of a corrected word nvim 0.12.6's upper and lower case.

A postponed prefix, a compound part and a NOBREAK part take their case from the part of the bad word they
stand for. For a part without a letter, also an empty one, nvim looks at the letter that follows it.
usage: spell_suggest_case_parity.py [binary]
"""

import sys

from _same_answers import compare

SCRIPT = r"""
call mkdir('spell')
set rtp^=.
func Make(name, affixes, words)
  call writefile(['SET UTF-8'] + a:affixes, a:name . '.aff')
  call writefile([len(a:words)] + a:words, a:name . '.dic')
  exe 'silent mkspell! spell/' . a:name a:name
endfunc
let s:prefix = ['PFXPOSTPONE', 'NEEDAFFIX N', 'PFX A Y 1', 'PFX A 0 re .', 'PFX B Y 2', 'PFX B 0 un [t]', 'PFX B 0 é- [^t]']
call Make('prefix', s:prefix, ['foo/AN', 'fo', 'test/AB', 'Paris/A', 'été/B', 'ab'])
call Make('both', s:prefix + ['COMPOUNDFLAG c'], ['foo/Ac', 'bar/ABc', 'é/c', '-/c'])
call Make('nobreak', ['NOBREAK'], ['ae', 'e', 'foo', 'Ab', '-'])
call Make('compound', ['COMPOUNDFLAG c', 'COMPOUNDMIN 1'], ['foo/c', 'bar/c', 'é/c', '-/c', '1/c'])
call Make('plain', [], ['foo', 'the', 'Paris', 'NATO', "o'clock", 'état'])
let s:words = ['foo', 'Foo', 'FOO', 'fOO', 'FOo', 'fOo', 'refo', 'REfoo', 'Refo', 'reFoo', 'rEFOO', 'untst', 'UNTST', 'Untst', 'unTst',
      \ 'bE', 'be', 'Be', 'BE', 'bEe', 'x É', 'X é', 'x é', 'X É', 'ÉTAT', 'Ètat', 'étÉ', '-Foo', '-FOO', '--foo', '1FOO', '1Foo', 'foo-BAR', 'Foo-bar',
      \ 'fooBar', 'FOOBAR', 'FoobAr', 'fobAR', '-', 'A', 'É', 'thE', 'hte', 'HTE', 'Hte', 'the the', 'The Hte', 'THE HTE', 'parIs', "O'CLOK", "O'clok", 'ßfoo', '日Foo', '日 FOO']
for s:lang in ['prefix', 'both', 'nobreak', 'compound', 'plain', 'prefix,compound', 'nobreak,nobreak']
  exe 'setlocal spell spelllang=' . s:lang
  for s:word in s:words
    call add(g:o, join([s:lang, s:word, string(spellsuggest(s:word, 40)), string(spellsuggest(s:word, 12, 1))], ' | '))
  endfor
  for s:text in ['foO bE', 'x É foo', 'REFO', 'reFO untSt', '-FOo']
    for s:key in ['z=', 'l2z=', '$3z=', 'vlz=', 'vz=']
      call setline(1, s:text)
      call cursor(1, 1)
      exe 'silent normal! ' . s:key . (s:key =~ '\d' ? '' : "2\<CR>")
      call add(g:o, join([s:lang, s:text, s:key, getline(1), string(getpos('.'))], ' | '))
    endfor
  endfor
  for s:word in s:words
    call add(g:o, join([s:lang, s:word, string(spellbadword(s:word))], ' | '))
  endfor
endfor
"""

if __name__ == "__main__":
    raise SystemExit(compare(sys.argv, SCRIPT))
