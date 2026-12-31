#!/usr/bin/env python3
"""A function without a name goes when its last reference goes, in whatever value that reference was, like in nvim 0.12.6.

A Funcref that was cleared as part of a list or a dictionary gave its text back but not its reference: no numbered
function (`function d.f()`) and no lambda that was passed by name was ever freed.

usage: function_reference_release_parity.py <binary>
"""

import sys

from _same_answers import compare

HOLDERS = {
    "variable": ["let g:H = F", "unlet g:H"],
    "list": ["let g:H = [F, F]", "unlet g:H"],
    "nested": ["let g:H = [[{'a': [F]}]]", "unlet g:H"],
    "dict": ["let g:H = {'x': F}", "unlet g:H"],
    "item removed": ["let g:H = [F, 1]", "call remove(g:H, 0)"],
    "item replaced": ["let g:H = [F, 1]", "let g:H[0] = 2"],
    "key removed": ["let g:H = {'x': F}", "call remove(g:H, 'x')"],
    "slice": ["let g:H = [F, F, F]", "let g:H = g:H[2:0]"],
    "filter": ["let g:H = [F, 1]", "call filter(g:H, 'v:key')"],
    "copy": ["let g:H = deepcopy([F])", "unlet g:H"],
    "partial": ["let g:H = function(F, [1], {})", "unlet g:H"],
    "argument": ["let g:H = function('tr', [F])", "unlet g:H"],
    "lambda": ["let g:H = {-> F}", "unlet g:H"],
    "buffer variable": ["new | let b:h = F", "bwipe!"],
    "lua": ["let g:H = luaeval('{_A[1], 1}', [F])", "unlet g:H | lua collectgarbage() collectgarbage()"],
    "return value": ["function! G(F)\nreturn [a:F]\nendfunction\ncall G(F)", "delfunction G"],
    "timer": ["let g:H = timer_start(1, F)", "call timer_stop(g:H) | sleep 10m"],
    "cycle": ["let g:H = [F] | call add(g:H, g:H)", "unlet g:H | let v:testing = 1 | call test_garbagecollect_now()"],
    "extend": ["let g:H = extend([1], [F])", "unlet g:H"],
}
KINDS = {
    "numbered": "let s:d = {}\nfunction s:d.f(...)\nreturn 0\nendfunction\nlet F = get(s:d, 'f')\nunlet s:d",
    "lambda": "let F = {... -> 0}\nlet F = function(get(F, 'name'))",
}


def script() -> str:
    lines = ["function! Alive(name)\ntry\ncall execute('function {''' . a:name . '''}')\nreturn 1\ncatch\nreturn v:exception\nendtry\nendfunction"]
    for kind, make in KINDS.items():
        for name, (hold, release) in HOLDERS.items():
            lines += [
                "try", make, "let g:name = get(F, 'name')", *hold.split("\n"), "unlet F",
                f"let g:before = Alive(g:name) | {release}",
                f"call add(g:o, '{kind}, {name}: ' . g:before . ' ' . substitute(string(Alive(g:name)), '\\d\\+$', 'N', ''))",
                "catch", f"call add(g:o, '{kind}, {name}: ' . v:exception)", "endtry", "unlet! F",
            ]
    return "\n".join(lines)


if __name__ == "__main__":
    sys.exit(compare(sys.argv, script()))
