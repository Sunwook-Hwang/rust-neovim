#!/usr/bin/env python3
"""`:let [a, b; c] = list` when one of the targets refuses its value: which of the others get theirs, and
which messages come. Every target stands first, in the middle, last and behind the `;`, with a value it takes
and with those it refuses, locked and not, for each operator, in `:let`, `:const` and `:for`, at the top level
and in a function. The answers are those of nvim 0.12.6.

Usage: let_several_targets_parity.py [BINARY]
"""
from __future__ import annotations

import sys

from _same_answers import compare

TARGETS = ["g:n", "g:fixed", "g:new", "g:l[0]", "g:l[9]", "g:l[0:1]", "g:l[1:]", "g:d.a", "g:d.new", "g:d['a']", "g:w.a", "g:z[0]",
           "g:z[2]", "g:z[7]", "g:z[0:1]", "g:z[1:]", "g:z[:]", "g:n[0]", "g:n.a", "g:t[0]", "g:none[0]", "g:none.a", "g:d.none.a", "&ts", "&nosuch",
           "$LET_X", "@a", "@~", "v:count", "v:errmsg", "g:Func", "g:func", "1x", "g:{'n'}", "g:l[0][0]", "g:d.l[0]", "g:d.z[0]"]
VALUES = ["7", "-1", "256", "'text'", "[1, 2]", "[1]", "{}", "0z0102", "0z01", "v:null", "function('len')"]
OPERATORS = ["=", "+=", "-=", ".=", "..="]
FORMS = ["let [{t}, g:s] {o} [{v}, 'new']", "let [g:r, {t}, g:s] {o} ['r', {v}, 'new']", "let [g:s, {t}] {o} ['new', {v}]",
         "let [{t}; g:s] {o} [{v}, 5]", "let [g:s; {t}] {o} ['new', {v}]", "let [ {t} , g:s ] {o} [{v}, 'new'] | let g:after = 1",
         "let {t} {o} {v} | let g:after = 1"]
PLAIN = ["const [{t}, g:s] = [{v}, 'new']", "for [{t}, g:s] in [[{v}, 'new'], [{v}, 'more']] | let g:after += 1 | endfor",
         "for {t} in [{v}, 3] | let g:after += 1 | endfor", "call Within('let [{t}, g:s] = [{v}, 5]')"]

SCRIPT = r"""
func Seen(d, k, c)
  let g:seen += [a:k]
endfunc
func Reset(locked)
  unlet! g:new g:fixed g:s g:r g:func g:Func
  let g:n = 1
  let g:t = 'abc'
  let g:l = [[1], 2, 3]
  let g:d = #{a: 1, l: [1, 2], z: 0z0a0b}
  let g:w = #{a: 1}
  call dictwatcheradd(g:w, '*', function('Seen'))
  let g:z = 0z010203
  const g:fixed = 1
  let [g:s, g:r, g:after, g:seen] = ['old', 'old', 0, []]
  let $LET_X = 'env'
  set ts=8
  call setreg('a', 'reg')
  if a:locked
    lockvar g:n g:l g:d g:w g:z g:t
  endif
endfunc
func State()
  let state = [&ts, $LET_X, @a, v:count]
  for name in ['n', 'new', 'fixed', 'l', 'd', 'w', 'z', 't', 's', 'r', 'after', 'seen', 'func', 'Func']
    let state += [get(g:, name, 'none')]
  endfor
  return string(state)
endfunc
func Within(line)
  exe a:line
  let g:after = 2
endfunc
func Run(line)
  exe a:line
endfunc
func Case(line)
  for locked in [0, 1]
    for how in ['silent!', 'try']
      call Reset(locked)
      let [v:errmsg, error] = ['', '']
      if how == 'try'
        try
          call Run(a:line)
        catch
          let error = v:exception
        endtry
      else
        redir => error
        silent! call Run(a:line)
        redir END
      endif
      let message = v:errmsg
      unlockvar g:n g:l g:d g:w g:z g:t
      call add(g:o, substitute(a:line .. ' | ' .. locked .. how .. ' | ' .. error .. ' | ' .. message .. ' | ' .. State(), '\n', '\\n', 'g'))
    endfor
  endfor
endfunc
"""


def lines():
    for target in TARGETS:
        for value in VALUES:
            if value.startswith("0z") and target in ("g:l[0:1]", "g:l[1:]"):
                continue  # nvim takes the Blob for a List and ends with a signal
            for form in FORMS:
                for operator in OPERATORS if value in ("7", "'text'", "0z0102", "[1, 2]") else ["="]:
                    yield form.format(t=target, o=operator, v=value)
            for form in PLAIN:
                yield form.format(t=target, v=value)


def quoted(text: str) -> str:
    return "'" + text.replace("'", "''") + "'"


if __name__ == "__main__":
    raise SystemExit(compare(sys.argv, SCRIPT + "\n".join(f"call Case({quoted(line)})" for line in lines())))
