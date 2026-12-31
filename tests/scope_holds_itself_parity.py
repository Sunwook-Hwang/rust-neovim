#!/usr/bin/env python3
"""A value that leads back to the variables it is in, or whose message changes them, as in nvim 0.12.6.

The content of a dictionary lies behind a cell. Whoever releases a value or shows a message while the cell is
borrowed ends the editor when that value holds the dictionary (`let g:x = [g:] | let g:x = 1`) or the message goes
to one of its variables (`v:errmsg`). usage: scope_holds_itself_parity.py [binary]
"""

import sys

from _same_answers import DEFAULT, _answers, compare

HEAD = r"""
func Note(...)
  call add(g:o, substitute(join(map(copy(a:000), {_, v -> string(v)}), ' | '), '0x\x\+', 'P', 'g'))
endfunc
func Try(lines)
  let v:['errmsg'] = ''
  call add(g:o, join(a:lines, ' | '))
  try
    " A function would have `l:` and `a:` of its own.
    call writefile(a:lines, 'case.vim')
    source case.vim
  catch
    call Note(v:exception)
  endtry
  call Note(type(v:errmsg), type(v:errmsg) == v:t_string ? v:errmsg : len(v:errmsg))
endfunc
func Rounds(n)
  for i in range(a:n)
    let scopes = [l:, g:, a:]
  endfor
  return len(scopes)
endfunc
func Nested()
  let l:Own = {'l': l:, 'a': a:}
  let l:Own = function('len', [l:])
  let l:Own = 0
  return l:Own
endfunc
"""

# A variable that has its own scope gets another value.
HOLDERS = ["[%s]", "{'k': [%s]}", "[[%s]]", "{'k': %s, 'l': 1}", "function('len', [%s])", "function('Rounds', %s)", "[1, 'a', %s]"]
STORES = [
    "let {0} = 1",
    "let {0} = []",
    "let [{0}, g:other] = [1, 2]",
    "for {0} in [1, 2] | endfor",
    "redir => {0} | echo 'a' | redir END",
    "unlet {0}",
    "const g:Other = {0} | unlet {0} g:Other",
    "call extend({1}, {{'{2}': 5}})",
    "call remove({1}, '{2}')",
    "call filter({1}, 'v:key !=# \"{2}\"')",
]


def stores() -> list[list[str]]:
    found = []
    for scope in ("g:", "b:", "w:", "t:", "s:"):
        name = scope + "Holder"
        for holder in HOLDERS:
            made = f"let {name} = " + holder % scope
            # A list with a dictionary in it has no `.=`; the others take the same way as `=`.
            for store in STORES if scope in ("g:", "s:") else STORES[:2] + STORES[5:6]:
                store = store.format(name, scope, "Holder")
                if scope == "g:" and store.startswith("call filter"):
                    continue  # it would take out what this test needs
                found.append([made, store, f"call Note(get({scope}, 'Holder', 'gone'))", f"silent! unlet {name}"])
    return found


OTHER = [
    ["let g:x = [g:]", "let g:x += [1]", "call Note(len(g:x))", "let g:x = 0"],
    ["let g:x = ['a', g:]", "let [a, b] = g:x", "let g:x = 0", "let b = 0", "call Note(a)"],
    ["call Note(Rounds(1), Rounds(3), Nested())"],
    [
        "call setbufvar(1, 'x', [b:])",
        "call setbufvar(1, 'x', 1)",
        "call settabvar(1, 'y', [t:])",
        "call settabvar(1, 'y', 1)",
        "call setwinvar(1, 'z', [w:])",
        "call setwinvar(1, 'z', 2)",
        "call Note(b:x, t:y, w:z)",
    ],
    ["let g:x = [g:]", "call timer_start(0, {t -> execute('let g:x = 1')})", "sleep 50m", "call Note(g:x)"],
    ["let g:x = [g:]", "call nvim_set_var('x', 3)", "call Note(g:x)"],
    ["let g:x = [g:]", "call nvim_del_var('x')", "call Note(exists('g:x'))"],
    ["let g:x = [g:]", "lua vim.g.x = 4", "call Note(g:x)"],
    ["let g:x = [g:]", "lua vim.g.x = nil", "call Note(exists('g:x'))"],
    # `v:`: the old value goes.
    ["let v:errors = [v:]", "let v:errors = []", "call Note(v:errors)"],
    ["let v:errors = [v:]", "call assert_equal(1, 2)", "call Note(len(v:errors))", "let v:errors = []"],
    ["let v:['errors'] = {'a': [v:]}", "call assert_equal(1, 2)", "call Note(len(v:errors))", "let v:errors = []"],
    [
        "let v:completed_item = {'word': 'a', 'user_data': [v:]}",
        "let v:completed_item = {}",
        "call Note(v:completed_item)",
    ],
    ["let v:['errmsg'] = [v:]", "call Note(type(v:errmsg))", "echoerr 'x'"],
    ["let v:['statusmsg'] = [v:]", "echomsg 'y'", "call Note(type(v:statusmsg))"],
    [
        "let g:d = {'a': [v:], 'b': 1}",
        "call foreach(g:d, {k, v -> [execute('unlockvar g:d'), extend(g:d, {'a': 1})]})",
        "call Note(g:d)",
    ],
    ["let g:d = {'a': [v:], 'b': 1}", "call map(g:d, {k, v -> [execute('unlockvar g:d|let g:d.a=2'), 3][1]})", "call Note(g:d)"],
    ["call Note(map([[v:], [v:], 1], 'type(v:val)'), filter([[v:], 2], 'type(v:val) == 0'))"],
    ["call Note(map({'a': [v:]}, 'len(v:key)'), len(map(copy(v:), 'type(v:val)')) == len(v:))"],
    # The message about a value that is no text goes to `v:errmsg`.
    ["let v:['scrollstart'] = []", "echomsg 'x'", "echomsg 'y'", "let v:scrollstart = ''"],
    [
        "autocmd InsertCharPre * let v:['char'] = [1]",
        "silent! exe \"normal! ix\\<Esc>\"",
        "call Note(getline(1), v:errmsg)",
        "autocmd! InsertCharPre",
        "%d _",
    ],
    [
        "autocmd InsertCharPre * let v:['char'] = {'v': v:}",
        "silent! exe \"normal! ixy\\<Esc>\"",
        "call Note(getline(1), v:errmsg)",
        "autocmd! InsertCharPre",
        "%d _",
    ],
    [
        "call writefile(['a'], 'changed.txt')",
        "edit changed.txt",
        "call setline(1, 'here')",
        "autocmd FileChangedShell * let v:['fcs_choice'] = [1]",
        "call writefile(['b', 'ccccc'], 'changed.txt')",
        "call system('touch -t 200101010101 changed.txt')",
        "silent! checktime",
        "call Note(getline(1), v:errmsg)",
        "autocmd! FileChangedShell",
        "enew!",
    ],
    # The type of a `v:` variable stays, whatever Lua makes of the value on the way.
    *[
        ["try", f"lua vim.v.{name} = {{{key} = 1}}", "catch", "call Note(v:exception)", "endtry", f"call Note(type(v:{name}), v:{name})"]
        for name in ("errmsg", "statusmsg", "searchforward", "hlsearch", "count", "scrollstart", "char", "errors")
        for key in (r"['a\0b']", "[1]", "a")
    ],
    ["lua vim.g.z = {['a\\0b'] = 1}", "call Note(g:z)", "lua vim.g.z = vim.g.z", "call Note(g:z)"],
    # A value of unknown kind behind the arguments is no value to copy: E118 alone.
    ["let g:Q = function(function('Note', range(20)), range(5))", "echo call(g:Q, [])"],
    ["let g:Q = function('len', [g:])", "let g:Q = function(g:Q, [1])", "echo g:Q()"],
]


def script() -> str:
    quote = lambda text: "'" + text.replace("'", "''") + "'"
    return HEAD + "\n".join(f"call Try([{', '.join(map(quote, case))}])" for case in stores() + OTHER)


# nvim itself ends with SIGSEGV here.
ALONE = """
let v:['searchforward'] = [v:]
let v:['hlsearch'] = [v:]
let @/ = 'a'
call setline(1, ['a', 'a'])
silent! normal! n
nohlsearch
set hlsearch
call add(g:o, type(v:hlsearch) .. type(v:searchforward))
"""


def main() -> int:
    if failed := compare(sys.argv, script(), seconds=20):
        return failed
    alone = _answers(sys.argv[1] if len(sys.argv) > 1 else DEFAULT, ALONE, 1, 20)
    if not alone[0].startswith("run 0: exit 0") or alone[1:] != ["00"]:
        print(f"FAIL: a number of v: that holds v: gives {alone}")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
