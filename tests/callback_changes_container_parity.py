#!/usr/bin/env python3
"""A callback that changes the Blob, List, Dict or String it is called for, as in nvim 0.12.6 (#716).

map(), mapnew(), filter(), foreach(), indexof(), reduce(), sort() and uniq() look at the container again after each
call. map() over a Blob that its callback made shorter ended rvim. nvim itself reads or moves memory that is not
there with some of them; what rvim does there is written by hand. usage: callback_changes_container_parity.py [binary]
"""

import sys

from _same_answers import DEFAULT, _answers, compare

HEAD = r"""
func Do(change, result)
  exe a:change
  return a:result
endfunc
func Try(value, change, call)
  let g:c = eval(a:value)
  let g:calls = []
  let g:other = 0
  let result = ''
  try
    let result = eval(a:call)
  catch
    let result = v:exception
  endtry
  silent! unlockvar! g:c
  call add(g:o, join([a:value, a:change, a:call, string(result), string(g:c), string(g:calls)], ' | '))
  " What the container is afterwards must be whole.
  if type(g:c) == v:t_blob || type(g:c) == v:t_list
    call add(g:c, 7)
    call add(g:o, string(g:c) .. len(g:c))
  endif
endfunc
func At(i, v, when, change, result)
  let g:calls += [[a:i, a:v]]
  return len(g:calls) == a:when + 1 ? Do('unlockvar! g:c | ' .. a:change, a:result) : a:result
endfunc
"""
SHRINK = ["call remove(g:c, 1, -1)", "call remove(g:c, 0, -1)", "call remove(g:c, -1)", "call remove(g:c, 0)"]
GROW = ["call add(g:c, 5)", "call insert(g:c, 5)", "call extend(g:c, g:c[:1])"]
REPLACE = ["let g:c = 0", "let g:c[0] = 8", "let g:c[-1] = 8", "let g:c[0:1] = g:c[2:3]", "call map(g:c, 'v:val + 1')", "call reverse(g:c)"]
FREE = ["call remove(g:c, 'a')", "call filter(g:c, 0)"]
DICT = ["call remove(g:c, 'd')", "let g:c.a = 8", "let g:c = 0"]


def script(cases: list[tuple[str, str, str]]) -> str:
    quote = lambda text: "'" + text.replace("'", "''") + "'"
    return HEAD + "\n".join(f"call Try({', '.join(map(quote, case))})" for case in cases)


def cases() -> tuple[list, list]:
    """The cases to compare, and those where nvim uses memory that is not there."""
    compared, alone = [], []
    for value, sort_of in (("0z01020304", "blob"), ("[1, 2, 3, 4]", "list")):
        for change in SHRINK + GROW + REPLACE:
            for when in (0, 2, 3):
                quoted = change.replace("'", "''")
                for name in ("map", "mapnew", "filter", "foreach"):
                    for result in (0, 1, 9):
                        # A callback that always adds would never end.
                        call = f"{name}(g:c, {{i, v -> At(i, v, {when}, '{quoted}', {result})}})"
                        moves = (name == "filter" and result == 0) or name == "mapnew"
                        unsafe = change in SHRINK if sort_of == "list" else moves and change in SHRINK + GROW
                        (alone if unsafe else compared).append((value, change, call))
                into = alone if sort_of == "list" and change in SHRINK else compared
                into.append((value, change, f"indexof(g:c, {{i, v -> At(i, v, {when}, '{quoted}', 0)}})"))
                into.append((value, change, f"reduce(g:c, {{i, v -> At(i, v, {when}, '{quoted}', i + v)}})"))
    for change in SHRINK + GROW:
        for name in ("sort", "uniq"):
            for result in (-1, 0, 1):
                quoted = change.replace("'", "''")
                alone.append(("[3, 1, 2, 2]", change, f"{name}(g:c, {{a, b -> At(a, b, 1, '{quoted}', {result})}})"))
    for change in DICT + FREE:
        for when in (0, 2):
            quoted = change.replace("'", "''")
            for name in ("map", "mapnew", "filter", "foreach"):
                (alone if change in FREE else compared).append(("{'a': 1}", change, f"{name}(g:c, {{i, v -> At(i, v, {when}, '{quoted}', 1)}})"))
    for name in ("map", "mapnew", "filter", "foreach"):
        compared.append(("'abcd'", "let g:c = ''", f"{name}(g:c, {{i, v -> At(i, v, 1, 'let g:c = ''''', 'x')}})"))
    compared.append(("'abcd'", "let g:c = ''", "reduce(g:c, {i, v -> At(i, v, 1, 'let g:c = ''''', v .. i)})"))
    return compared, alone


def main() -> int:
    binary = sys.argv[1] if len(sys.argv) > 1 else DEFAULT
    compared, alone = cases()
    answers = _answers(binary, script(alone), 1)
    if answers[0] != "run 0: exit 0, said ''" or len(answers) < len(alone) + 1:
        print(f"FAIL: {answers[0][:600]}, {len(answers)} answers")
        return 1
    for line in answers[1:]:
        # The Blob ends with the 7 that was added.
        if line.startswith("0z") and " | " not in line and not line[:-1].endswith("07"):
            print(f"FAIL: {line}")
            return 1
    return compare(sys.argv, script(compared))


if __name__ == "__main__":
    sys.exit(main())
