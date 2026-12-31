#!/usr/bin/env python3
"""What `:lockvar`, `:unlockvar`, `:const` and every way to change a variable do to its locks, as in nvim 0.12.6 (#863).

A variable has a flag for `:lockvar`, its value has a lock, and a container has one too. A scope like `g:` is a variable
itself, which rvim keeps in the dictionary: `:lockvar 0 g:` left no trace, and islocked("g:") was 0.

Each place is locked in each way, then one thing is done to it. The message, the locks of all places and the values are
compared with nvim: at the top level for `g:`, `b:`, `w:`, `t:`, `s:` and `v:`, and in functions for `l:`, `a:` and `self`,
where the next call must not see a lock of the last one.

Usage: locks_of_variables_parity.py [BINARY]
"""
import sys
from itertools import zip_longest
from pathlib import Path

from _editor_env import oracle_path
from _same_answers import DEFAULT, _answers

LOCKS = ["", "lockvar 0 @", "lockvar 1 @", "lockvar @", "lockvar! @", "lockvar! @ | unlockvar 0 @", "lockvar! @ | unlockvar 1 @", "unlockvar! @"]
# "@" is the place.
OPS = ["", "let @ = 5", "let @ = 'text'", "let @ = [7]", "let @ = {'k': 7}", "let @ += 1", "let @ ..= 'x'", "let @ += [8]", "let [@, g:other] = [1, 2]",
       "const @ = 1", "unlet @", "unlet! @", "for @ in [7, 8] | endfor", "for [@, g:other] in [[7, 8]] | endfor",
       "call add(@, 9)", "call insert(@, 9)", "call extend(@, [9])", "call extend(@, {'k': 9, 'new': 9})", "call extend(@, {'k': 9}, 'keep')",
       "call extend(@, {'k': 9}, 'error')", "call extend(@, @)", "call extendnew(@, {'k': 9})", "call remove(@, 0)", "call remove(@, 0, 1)", "call remove(@, 'k')",
       "call remove(@, 'none')", "call filter(@, 'v:key isnot# \"k\"')", "call filter(@, 'v:key isnot 0')", "call map(@, 'v:key is# \"k\" ? 3 : v:val')",
       "call mapnew(@, '1')", "call sort(@)", "call reverse(@)", "call uniq(@)", "let g:other = copy(@) | lockvar 1 g:other | let g:other = [1]",
       "let g:other = @", "let g:other = @ | unlockvar! g:other", "let g:other = [@] | lockvar! g:other", "let g:other = deepcopy(@)",
       "let @.k = 6", "let @['fresh'] = 6", "unlet @.k", "let @[0] = 6", "let @[0:0] = [6]", "unlet @[0]", "unlet @[0:0]", "let @[1][0] = 6", "let @.l[0] = 6",
       "lockvar 1 @.k", "lockvar 1 @[0]", "lockvar 2 @[0:]", "unlockvar @.k", "unlockvar @[1]", "lockvar @.none", "lockvar @[9]", "let g:other = islocked('@.none')",
       "let g:other = islocked('@[0:1]')", "let g:other = islocked('@ x')", "func @.k()\nendfunc", "func! @.made()\nendfunc", "let @ =<< trim END\nline\nEND",
       "let g:other = Watched(@)",
       "call map(@, {k, v -> execute('unlet @[0]') .. string(v)})", "call map(@, {k, v -> execute('lockvar! @') .. string(v)})",
       "call map(@, {k, v -> execute('unlockvar! @') .. string(v)})", "call filter(@, {k, v -> execute('let @.k = 2') is 0})", "call filter(@, {k, v -> execute('call remove(@, 0)') is 0})",
       "call sort(@, {a, b -> execute('unlockvar! @') is 0})", "call sort(@, {a, b -> execute('call add(@, 1)') is 0})", "for x in @ | lockvar! @ | endfor", "for x in @ | unlet! @ | endfor",
       "sandbox let @ = 5", "sandbox let @ += 1", "sandbox unlet @", "sandbox let @.k = 4", "sandbox lockvar @", "sandbox call remove(@, 'k')", "sandbox call extend(@, {'k': 4})",
       "delfunction @.k", "delfunction! @.none",
       "redir => @ | redir END", "lua local n = ('@'):match('^[gbwtv]:([%w_]+)$') if n then vim[('@'):sub(1, 1)][n] = 4 end",
       "lua local n = ('@'):match('^[gbwtv]:([%w_]+)$') if n then vim[('@'):sub(1, 1)][n] = nil end"]
# nvim 0.12.6 ends with a signal after flatten() of a locked List.
UNLOCKED = ["call flatten(@)"]
# These take NAME, the place without its scope.
NAMED = ["call setbufvar('', 'NAME', 4)", "call setwinvar(0, 'NAME', 4)", "call settabvar(1, 'NAME', 4)", "call settabwinvar(1, 1, 'NAME', 4)", "call nvim_set_var('NAME', 4)",
         "call nvim_buf_set_var(0, 'NAME', 4)", "call nvim_win_set_var(0, 'NAME', 4)", "call nvim_tabpage_set_var(0, 'NAME', 4)", "call nvim_set_vvar('NAME', 4)", "call nvim_del_var('NAME')",
         "call nvim_buf_del_var(0, 'NAME')", "call nvim_win_del_var(0, 'NAME')", "call nvim_tabpage_del_var(0, 'NAME')", "let g:other = getbufvar('', 'NAME', 'no')",
         "let $LATE = '' | call timer_start(0, function('Late', ['let @ = 4'])) | call wait(2000, '$LATE isnot# \"\"', 1) | let g:other = $LATE"]
PLACES = ["g:n", "g:t", "g:l", "g:l[0]", "g:l[1]", "g:d", "g:d.k", "g:d.l", "g:z", "g:F", "g:P", "g:alias", "g:null", "g:missing", "g:", "b:", "w:", "t:", "s:", "v:",
          "b:x", "w:x", "t:x", "s:x", "s:l", "b:changedtick", "v:count", "v:errmsg", "v:errors", "v:event", "v:true", "v:lnum", "v:fname_in", "v:searchforward", "v:exception", "v:testing", "v:oldfiles", "v:completed_item", "v:t_list",
          "$LOCKED", "&ts", "@a"]
SHOWN = ["g:", "b:", "w:", "t:", "s:", "v:", "g:n", "g:t", "g:l", "g:l[0]", "g:l[1]", "g:l[1][0]", "g:d", "g:d.k", "g:d.l", "g:d.l[0]", "g:d.d", "g:d.d.e", "g:z", "g:F", "g:P", "g:alias",
         "g:alias[1]", "g:null", "b:x", "w:x", "t:x", "s:x", "s:l", "s:l[0]", "b:changedtick", "v:count", "v:errmsg", "v:errors", "v:event", "v:argv", "v:argv[0]", "v:true",
         "v:oldfiles", "v:completed_item", "v:t_list", "g:other"]
INNER = ["l:", "a:", "l:n", "n", "l:l", "l:l[1]", "l:d", "l:d.k", "l:me", "l:deep", "a:x", "a:li", "a:li[1]", "a:di", "a:di.k", "a:0", "a:1", "a:2", "a:000", "a:000[1]", "a:firstline",
         "a:lastline", "l:self", "self", "self.k", "l:missing", "a:missing", "outer"]
INNER_SHOWN = [*INNER, "self.l[0]", "a:li[1][0]", "a:000[1][0]", "l:l[1][0]"]

SCRIPT = r"""
func Locks(names)
  return join(map(copy(a:names), {_, name -> Lock(name)}), ' ')
endfunc
func Lock(name)
  try
    return islocked(a:name)
  catch
    return matchstr(v:exception, 'E\d\+')
  endtry
endfunc
func Values()
  return string([get(g:, 'n', 'no'), get(g:, 't', 'no'), get(g:, 'l', 'no'), get(g:, 'd', 'no'), get(g:, 'z', 'no'), get(g:, 'null', 'no'), type(get(g:, 'other', 'no')),
  \ get(g:, 'k', 'no'), get(b:, 'x', 'no'), get(w:, 'x', 'no'), get(t:, 'x', 'no'), get(s:, 'x', 'no'), get(s:, 'l', 'no'), v:count, v:errors, v:oldfiles, v:completed_item])
endfunc
func Fresh()
  if type(get(g:, 'other')) >= v:t_list | unlet g:other | endif
  unlockvar! g: b: w: t: s: v:
  unlockvar! s:x s:l v:errors v:oldfiles v:completed_item v:argv
  for name in ['n', 't', 'l', 'd', 'z', 'F', 'P', 'alias', 'null', 'missing', 'other', 'k', 'new', 'fresh', 'made']
    for scope in [g:, b:, w:, t:, s:]
      if has_key(scope, name) | call remove(scope, name) | endif
    endfor
  endfor
  let [g:n, g:t, g:l, g:d, g:z, g:k] = [1, 'text', [2, [3, 4], 'c'], {'k': 1, 'l': [5, 6], 'd': {'e': 1}}, 0z0102, 1]
  let [g:F, g:P, g:alias, g:null] = [function('len'), function('len', [[1]]), g:l, v:_null_list]
  let [b:x, w:x, t:x, s:x, s:l] = [1, 1, 1, 1, [1, 2]]
  let [v:errors, v:oldfiles, v:errmsg] = [[], ['o', 'p'], '']
  let $LOCKED = 'env'
  set ts=8
endfunc
func Watch(dict, key, change)
  let $LATE = a:key .. string(a:change)
endfunc
func Watched(dict)
  let $LATE = ''
  call dictwatcheradd(a:dict, 'k', function('Watch'))
  try
    let a:dict.k = 8
  finally
    call dictwatcherdel(a:dict, 'k', function('Watch'))
  endtry
  return $LATE
endfunc
func Late(command, timer)
  let said = 'done'
  try
    execute a:command
  catch
    let said = v:exception
  endtry
  let $LATE = said
endfunc
func Case(lock, op, shown)
  call Fresh()
  let said = ''
  for command in [a:lock, a:op]
    try
      execute command
      let said ..= '|'
    catch
      let said ..= v:exception .. '|'
    endtry
  endfor
  let line = said .. Locks(a:shown) .. ' ' .. Values()
  return a:lock .. ' ; ' .. a:op .. ' -> ' .. substitute(line, '\n', '<nl>', 'g')
endfunc
func Inner(lock, op, asked)
  let body = ["func! Run(x, li, di, ...) dict range closure", "let [l:n, l:l, l:d, $SAID] = [1, [2, [3]], {'k': 1, 'l': [1]}, '']", "let l:me = [1] | call add(l:me, l:me)",
  \ "let l:deep = [[[[1]]]]", "let $FIRST = Locks2(@@)"]
  for command in [a:lock, a:op]
    let body += ["try", command, "let $SAID ..= '|'", "catch", "let $SAID ..= v:exception .. '|'", "endtry"]
  endfor
  let body += ["return $FIRST .. ' / ' .. $SAID .. ' / ' .. Locks2(@@) .. string([get(l:, 'n', 'no'), get(l:, 'l', 'no'), get(l:, 'd', 'no'), a:000, a:di, a:li, get(self, 'k', 'no')])", "endfunc"]
  let body = join(map(body, {_, line -> substitute(line, 'Locks2(@@)', a:asked, 'g')}), "\n")
  func! Outer() closure
    let outer = 1
    execute body
    let g:object = {'k': 1, 'l': [1], 'run': function('Run')}
    let [g:list, g:dict, g:rest] = [[1, [2]], {'k': 1}, [5]]
    let said = g:object.run(1, g:list, g:dict, 6, g:rest)
    let said ..= ' // ' .. Locks(['g:object', 'g:object.k', 'g:object.l', 'g:list', 'g:list[1]', 'g:dict', 'g:dict.k', 'g:rest', 'outer', 'l:', 'g:other', 'g:other[0]', 'g:other[1]', 'g:other.k', 'g:other.n', 'g:other.l', 'g:other.x', 'g:other.di', 'g:other.000', 'g:other.firstline'])
    return said .. ' // ' .. g:object.run(1, [1, [2]], {'k': 1}, 6, [5])
  endfunc
  let line = ''
  try
    let line = Outer()
  catch
    let line = v:exception
  endtry
  unlockvar! g:
  return 'in a function: ' .. a:lock .. ' ; ' .. a:op .. ' -> ' .. substitute(line, '\n', '<nl>', 'g')
endfunc
"""


# The results stay in a variable of a function, out of the way of what is done to g: and s:.
MAIN = r"""
  let out = []
  for place in places
    let text = escape(place, '&~\\')
    let name = matchstr(place, '^[gbwtsv]:\zs.*')
    for lock in locks
      for op in ops + (name =~ '^\w\+$' ? named : []) + (lock == '' ? unlocked : [])
        call add(out, Case(substitute(lock, '@', text, 'g'), substitute(substitute(op, '@', text, 'g'), 'NAME', name, 'g'), shown))
      endfor
    endfor
  endfor
  for place in inner
    for lock in locks
      for op in ops + (lock == '' ? unlocked : [])
        call add(out, Inner(substitute(lock, '@', place, 'g'), substitute(op, '@', place, 'g'), asked))
      endfor
    endfor
  endfor
  unlockvar! g:
  let g:o = out
endfunc
call Main()
"""


def quoted(text: str) -> str:
    return "'" + text.replace("'", "''") + "'"


def listed(name: str, texts: list[str]) -> str:
    """The texts in a List of the script; a line break in one is a <nl> there."""
    return f"  let {name} = map([{', '.join(quoted(text.replace(chr(10), '<nl>')) for text in texts)}], {{_, text -> substitute(text, '<nl>', \"\\n\", 'g')}})"


def script(places: list[str], inner: list[str]) -> str:
    # In the function itself: islocked() has to see its variables.
    asked = "string([" + ", ".join(f"islocked({quoted(name)})" for name in INNER_SHOWN if "missing" not in name) + "])"
    lists = {"shown": SHOWN, "locks": LOCKS, "ops": OPS, "unlocked": UNLOCKED, "named": NAMED, "places": places, "inner": inner}
    return "\n".join([SCRIPT, "func Main()", *(listed(name, texts) for name, texts in lists.items()), f"  let asked = {quoted(asked)}", MAIN])


def main() -> int:
    oracle = oracle_path()
    if oracle is None:
        print("SKIP: nvim 0.12.6 is not available")
        return 0
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else DEFAULT).resolve()
    answers, wrong = 0, 0
    # An editor for each place: nvim gets slow over many thousand of these cases.
    for places, inner in [*(([place], []) for place in PLACES), *(([], [place]) for place in INNER)]:
        source = script(places, inner)
        expected, actual = (_answers(editor, source, 1, 60, loud=True) for editor in (oracle, binary))
        answers += len(expected)
        if not places and sum(" // " in line for line in expected) < len(expected) // 2:
            print(f"FAIL {inner[0]}: the function does not run: {expected[1][:400]}")
            return 1
        differ = [pair for pair in zip_longest(expected, actual, fillvalue="") if pair[0] != pair[1]]
        wrong += len(differ)
        for nvim, rvim in differ[:2]:
            print(f"  nvim: {nvim[:900]}\n  rvim: {rvim[:900]}")
        if differ:
            print(f"FAIL {(places + inner)[0]}: {len(differ)} of {len(expected)} answers differ")
    print(f"{'FAIL' if wrong else 'ok'}: {wrong} of {answers} answers differ")
    return int(wrong > 0)


if __name__ == "__main__":
    sys.exit(main())
