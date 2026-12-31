#!/usr/bin/env python3
"""A null string, list or dictionary where a list of names or a text is expected, against nvim (#755).

A null string in the list of a -complete=customlist function is no match, an empty one is.

Usage: python3 tests/null_value_uses_parity.py [EDITOR]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))

SCRIPT = r"""
let g:S = v:_null_string
let g:L = v:_null_list
let g:D = v:_null_dict
let g:B = v:_null_blob
func! Names(...)
  return g:names
endfunc
func! Tried(what, code)
  let g:out = 'nothing'
  try
    exe a:code
  catch
    let g:out = v:exception
  endtry
  call writefile([a:what .. ': ' .. a:code .. '  =>  ' .. string(g:out)], $ANSWERS, 'a')
endfunc
command! -nargs=* -complete=customlist,Names List let g:out = <q-args>
command! -nargs=* -complete=custom,Names Text let g:out = <q-args>
lua vim.api.nvim_create_user_command('OfLua', function(o) vim.g.out = o.args end, { nargs = '*', complete = function() return vim.fn.eval('g:names') end })
for g:names in [['Mon', g:S], [g:S], [g:S, 'Mon', '', g:S, 'Tue'], [g:S, 1, 'Mon'], [g:L, 'a'], [g:D, 'a'], g:L, g:S, [], [''], g:D]
  for g:kind in ['customlist', 'custom']
    call Tried(string(g:names), "let g:out = getcompletion('', '" .. g:kind .. ",Names')")
  endfor
  for g:command in ['List', 'Text', 'OfLua']
    call Tried(string(g:names), "let g:out = getcompletion('" .. g:command .. " ', 'cmdline')")
    call Tried(string(g:names), "call feedkeys(':" .. g:command .. " \\<C-A>\\<CR>', 'xt')")
    call Tried(string(g:names), "call feedkeys(':" .. g:command .. " M\\<Tab>\\<Tab>\\<CR>', 'xt')")
  endfor
endfor
" The other places where a list of texts or a text can hold a null.
for g:code in [
  \ "let g:out = join([g:S, 'a', g:S], ',')", "let g:out = [g:S, ''] == ['', g:S]", "let g:out = index(['a', g:S], '')",
  \ "let g:out = sort(['b', g:S, 'a'])", "let g:out = uniq(['', g:S, 'a'])", "let g:out = copy([g:S])", "let g:out = deepcopy([g:S, g:L, g:D])",
  \ "let g:out = map([g:S], 'type(v:val) .. v:val')", "let g:out = filter([g:S, 'a'], 'v:val == \"\"')",
  \ "let g:out = extend(['a'], g:L)", "let g:out = extend({'a': 1}, g:D)", "let g:out = items(g:D)", "let g:out = keys(g:D)", "let g:out = values({'a': g:S})",
  \ "let g:out = has_key(g:D, 'a')", "let g:out = get(g:L, 0, 'none')", "let g:out = get(g:D, 'a', 'none')", "let g:out = count(g:L, g:S)", "let g:out = count(['', g:S], '')",
  \ "let g:out = max(g:L)", "let g:out = reverse(g:L)", "let g:out = g:L + ['a']", "let g:out = ['a'] + g:L", "let g:out = g:L == []", "let g:out = g:D == {}", "let g:out = g:L is v:_null_list",
  \ "let g:out = g:S == ''", "let g:out = g:S is ''", "let g:out = g:B == 0z", "let g:out = string([g:S, g:L, g:D, g:B])", "let g:out = json_encode([g:S, g:L, g:D])", "let g:out = msgpackdump([g:S, g:L, g:D])",
  \ "let g:out = split(g:S, ',')", "let g:out = split('a,b', g:S)", "let g:out = substitute(g:S, '^', 'x', '')", "let g:out = substitute('a', 'a', g:S, '')", "let g:out = matchlist(g:S, '.*')", "let g:out = matchstrlist([g:S, 'a'], '.*')",
  \ "let g:out = matchfuzzy(['a', g:S], 'a')", "let g:out = matchfuzzy(['a', g:S], g:S)", "let g:out = tr(g:S, 'a', 'b')", "let g:out = trim(g:S)", "let g:out = printf('%s|%d', g:S, 1)", "let g:out = printf(g:S)",
  \ "call setline(1, [g:S, 'x']) | let g:out = getline(1, '$')", "call append(0, [g:S]) | let g:out = getline(1, '$')", "call append(0, g:S) | let g:out = line('$')", "call append(0, g:L) | let g:out = line('$')", "call setline(1, g:L) | let g:out = getline(1)",
  \ "call setreg('a', [g:S, 'x']) | let g:out = getreg('a', 1, 1)", "call setreg('a', g:S) | let g:out = getregtype('a')", "call setreg('a', g:L) | let g:out = getreg('a', 1, 1)", "call setreg('a', 'x', g:S) | let g:out = getreg('a')",
  \ "call setqflist([], ' ', {'title': g:S, 'items': [{'text': g:S, 'filename': g:S, 'lnum': 1}]}) | let g:out = [getqflist({'title': 1}).title, len(getqflist()), getqflist()[0].text]",
  \ "call setqflist([], ' ', {'lines': [g:S, 'f:1:x'], 'efm': '%f:%l:%m'}) | let g:out = map(getqflist(), 'v:val.text')", "call setqflist([], ' ', {'lines': g:L}) | let g:out = len(getqflist())", "let g:out = setqflist(g:L)", "let g:out = setqflist([g:D])",
  \ "cexpr [g:S, 'f:1:x'] | let g:out = map(getqflist(), 'v:val.text')", "cexpr g:S | let g:out = getqflist()", "cexpr g:L | let g:out = getqflist()",
  \ "let g:out = complete_add(g:S)", "let g:out = expand(g:S)", "let g:out = glob(g:S)", "let g:out = fnamemodify(g:S, ':p:t')", "let g:out = simplify(g:S)", "let g:out = resolve(g:S)", "let g:out = bufexists(g:S)", "let g:out = bufname(g:S)",
  \ "let g:out = exists(g:S)", "let g:out = hlexists(g:S)", "let g:out = char2nr(g:S)", "let g:out = str2list(g:S)", "let g:out = list2str(g:L)", "let g:out = strwidth(g:S)", "let g:out = iconv(g:S, 'utf-8', 'latin1')",
  \ "let g:out = setenv('NULL_TEST', g:S) .. $NULL_TEST", "let g:out = matchadd(g:S, 'a')", "let g:out = setmatches(g:L)", "let g:out = sign_getdefined(g:S)", "let g:out = sign_placelist(g:L)", "let g:out = getbufvar('', g:S)", "let g:out = settabvar(1, g:S, 1)",
  \ "let g:out = writefile([g:S, 'a'], 'null.txt') .. string(readfile('null.txt'))", "let g:out = writefile(g:L, 'null.txt') .. string(readfile('null.txt'))", "let g:out = search(g:S, 'n')", "let g:out = searchpair(g:S, g:S, g:S, 'n')", "let g:out = luaeval('vim.inspect(_A)', [g:S, g:D, g:L])",
  \ "let g:out = call('len', [g:S])", "let g:out = call('join', [g:L])", "let g:out = function('len', g:L)()", "for g:x in g:L | endfor | let g:out = 'done'", "for g:x in g:S | endfor | let g:out = 'done'", "let [g:x; g:y] = [g:S] | let g:out = [g:x, g:y]", "let g:out = eval('g:S .. 1')", "let g:out = execute(g:S)", "let g:out = execute(g:L)", "let g:out = execute([g:S, 'echo 1'])",
  \ "let &titlestring = g:S | let g:out = &titlestring", "let &l:tags = g:S | let g:out = &l:tags", "let g:out = luaeval('#_A', g:L)", "let g:out = blob2list(g:B)", "let g:out = slice(g:S, 0)", "let g:out = slice(g:L, 0)", "let g:out = g:L[0:]", "let g:out = g:S[0:]", "let g:out = remove({'a': g:S}, 'a')", "let g:out = insert([], g:S)", "let g:out = repeat(g:S, 3)", "let g:out = repeat(g:L, 3)", "let g:out = histadd(g:S, 'x')",
  \ ]
  call Tried('code', g:code)
endfor
qall!
"""


def ask(binary: Path) -> list | str:
    with tempfile.TemporaryDirectory(prefix="null-values-") as tmp:
        home = Path(tmp)
        (home / "t.vim").write_text(SCRIPT)
        env = editor_env(binary, home, ANSWERS=str(home / "answers"))
        try:
            run = subprocess.run([str(binary), "--headless", "--clean", "-n", "-i", "NONE", "-S", str(home / "t.vim")],
                                 env=env, cwd=home, capture_output=True, timeout=30, stdin=subprocess.DEVNULL)
        except subprocess.TimeoutExpired as late:
            return f"did not end: {(late.stderr or b'')[-300:].decode(errors='replace')}"
        if not (home / "answers").exists():
            return f"ended with exit code {run.returncode}: {run.stderr[-300:].decode(errors='replace')}"
        return (home / "answers").read_text(errors="replace").splitlines()


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    got, want = ask(binary), ask(ORACLE)
    if isinstance(got, str) or isinstance(want, str):
        print(f"FAIL rvim {str(got)[:400]}\n  nvim {str(want)[:400]}")
        return 1
    wrong = [pair for pair in zip(want, got, strict=True) if pair[0] != pair[1]]
    for expected, answer in wrong[:20]:
        print(f"FAIL nvim {expected}\n  rvim {answer}")
    print(f"null_value_uses_parity: {len(want) - len(wrong)}/{len(want)} pass")
    return int(bool(wrong))


if __name__ == "__main__":
    raise SystemExit(main())
