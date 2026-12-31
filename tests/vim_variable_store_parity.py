"""Heredocs, `v:` variables that keep their type and names found by completion match nvim 0.12.6.

Heredocs come from a script, from one command with line breaks and from a function, with "trim", "eval"
and every error. The `v:` rows store each kind of value from Vimscript, `nvim_set_vvar()` and `vim.v`,
also with a watcher. The rest: `v:errors`, 'spellsuggest' and 'charconvert' expressions, `:menutrans`.

A write of the editor to a variable that `:lockvar` has locked unlocks it.

Usage: vim_variable_store_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PROBE = r"""
let g:out = []
func Try(tag, cmd) abort
  let v:errmsg = ''
  try
    let l:shown = execute(a:cmd)
    call add(g:out, strtrans(a:tag .. ' = ' .. l:shown .. ' / ' .. v:errmsg))
  catch
    call add(g:out, strtrans(a:tag .. ' ! ' .. v:exception .. ' / ' .. v:errmsg))
  endtry
endfunc
func Note(tag, value) abort
  call add(g:out, strtrans(a:tag .. ' ' .. string(a:value)))
endfunc
" heredocs of the script itself
let plain =<< END
one
  two

	three
END
call Note('plain', plain)
if 1
  let trimmed =<< trim MARK
      first
        second

    short
      last
  MARK
  call Note('trimmed', trimmed)
  let evaluated =<< trim eval MARK
    {1 + 2} is {string([1, 2])} and {{no}}
      é{"\t"}
  MARK
  call Note('evaluated', evaluated)
endif
let [a, b; rest] =<< END
1
2
3
4
END
call Note('unpacked', [a, b, rest])
const fixed =<< END
END
call Note('empty', fixed)
func Body() abort
  let l:x =<< trim eval END
    line {len('abc')}
  END
  return l:x
endfunc
call Note('function', Body())
let s:n = 0
for s:text in ["let g:h =<< END\none\ntwo\nEND", "let g:h =<< END\none\ntwo\nEND\nlet g:after = 'ran'", "let g:h =<< trim END\n  one\n    two\n  END",
      \ "let g:h =<< END\none", "let g:h =<< END\n", "let g:h =<< END\n\n\nEND\n", "let g:h =<< end\none\nend", "let g:h =<<\none\n.", "let g:h =<< END x\none\nEND",
      \ "let g:h =<< END \" note\none\nEND", "let g:h =<< trim eval END\n {1 +}\n {2}\nEND\nlet g:after = 'more'", "let g:h =<< eval END\na{b\nEND", "let g:h =<< eval END\na}b\nEND",
      \ "let g:h =<< eval trim END\n  {g:none}\nEND", "let g:h =<< trim\nx", "let g:h =<< eval\nx", "let g:h =<< END", "const g:h =<< END\nx\nEND", "let [g:h, g:i] =<< END\nx\nEND",
      \ "let g:h[0] =<< END\nx\nEND", "let g:h =<< trim END\n\tx\n  y\n\tEND", "if 0 | let g:h =<< END\nx\nEND\nendif", "lua << trim END\n  vim.g.h = {'lua'}\nEND", "lua << END\nvim.g.h = {'dot'}", "lua << end\nvim.g.h = 5\nend"]
  let g:h = 'old'
  let g:after = 'not run'
  call Try('exe ' .. s:n, s:text)
  call Note('exe ' .. s:n, [g:h, g:after])
  unlet g:h
  let s:n += 1
endfor
" v: variables that keep their type
let s:values = {'number': 7, 'string': 'text', 'digits': '12', 'float': 2.5, 'list': [1], 'dict': {'a': 1}, 'true': v:true, 'null': v:null, 'func': function('Note'), 'blob': 0z01, 'empty': ''}
func Watch(dict, key, change) abort
  call Note('watch ' .. a:key, [get(a:change, 'old', 'none'), get(a:change, 'new', 'none')])
endfunc
for s:watch in [0, 1]
  if s:watch
    call dictwatcheradd(v:, '*', function('Watch'))
  endif
  for s:name in ['errmsg', 'warningmsg', 'statusmsg', 'searchforward', 'hlsearch', 'errors', 'char', 'mouse_col', 'count', 'val', 'none_here', 'oldfiles', 'testing', 'swapchoice']
    for s:kind in sort(keys(s:values))
      let g:Value = s:values[s:kind]
      call Try(s:name .. ' let ' .. s:kind, 'let v:' .. s:name .. ' = g:Value')
      call Note('is', get(v:, s:name, 'missing'))
      call Try(s:name .. ' api ' .. s:kind, 'call nvim_set_vvar(s:name, g:Value)')
      call Note('is', get(v:, s:name, 'missing'))
      call Try(s:name .. ' lua ' .. s:kind, 'lua vim.v.' .. s:name .. ' = vim.g.Value')
      call Note('is', get(v:, s:name, 'missing'))
    endfor
  endfor
  call Try('add', 'let v:statusmsg ..= "more"')
  call Try('num', 'let v:searchforward -= 1')
endfor
call dictwatcherdel(v:, '*', function('Watch'))
let v:searchforward = 1
" a write of the editor takes the lock of :lockvar away
func Locked(tag) abort
  let l:names = ['hlsearch', 'shell_error', 'searchforward', 'count', 'count1', 'prevcount', 'mouse_win', 'mouse_col',
        \ 'operator', 'errmsg', 'char', 'echospace', 'windowid', 'lnum', 'statusmsg']
  call Note('locked ' .. a:tag, map(l:names, {_, name -> name .. islocked('v:' .. name)}))
endfunc
func Quiet(cmd) abort
  try
    silent! exe a:cmd
  catch
    call Note('caught', v:exception)
  endtry
endfunc
for s:step in ['set nohlsearch hlsearch', 'call system("exit 3")', "normal! ?one\r", 'normal! 3l', 'normal! "ayy', 'normal! yy',
      \ 'call feedkeys("l", "xt")', 'set columns=70', 'echo map([1, 2], "v:key + v:val")', 'nosuch', 'echo getcharstr(0)', 'echomsg "x"']
  lockvar 3 v:
  call Quiet(s:step)
  call Locked(s:step)
  for s:text in ['v:hlsearch = 0', 'v:searchforward = 0', 'v:mouse_win = 5', 'v:errmsg = "x"', 'v:count = 1', 'v:statusmsg = "x"']
    try
      exe 'let ' .. s:text
      call Note('changed', s:text)
    catch
      call Note('not changed', v:exception)
    endtry
  endfor
  unlockvar 3 v:
endfor
let v:searchforward = 1
" v:errors
for s:start in [[], ['x']]
  let v:errors = s:start
  call assert_equal(1, 2)
  call assert_true(0, 'message')
  call assert_match('a', "b\x01")
  call Note('errors', v:errors)
endfor
let v:errors = []
" names
let g:menutrans_one = 1
let g:menutrans_two = 2
let g:zz_kept = 3
let b:in_buffer = 1
let w:in_window = 1
let t:in_tab = 1
for s:pattern in ['', 'g:', 'b:', 'w:', 't:', 'v:', 'menu', 'g:menu', 'zz', 'v:errm', 'in_', 'x:', 'nothing']
  let s:names = getcompletion(s:pattern, 'var')
  call Note('names ' .. s:pattern, filter(s:names, 'v:val !~# "result"'))
endfor
menutrans clear
call Note('kept', [exists('g:menutrans_one'), exists('g:menutrans_two'), g:zz_kept])
let g:menutrans_one = 4
call Note('again', [g:menutrans_one, getcompletion('g:menu', 'var')])
" options with an expression
set spell spelllang=en
func Suggest(word) abort
  return g:suggest
endfunc
for g:suggest in [[['good', 5], ['better', 3]], [['one']], [[12, 1]], [['a', 'b']], [[[], 1]], [['w', []]], 'text', [], ['flat'], [['x', 1, 2]]]
  for s:expr in ['expr:Suggest(v:val)', 'expr:Suggest(v:val)[0:]']
    let &spellsuggest = s:expr
    call Try('suggest', 'echo spellsuggest("bad", 5)')
    call Note('val', exists('v:val'))
  endfor
endfor
let &spellsuggest = 'expr:nothing('
call Try('suggest', 'echo spellsuggest("bad", 5)')
func Convert() abort
  call Note('convert', [v:charconvert_from, v:charconvert_to, v:fname_in != '', v:fname_out != ''])
  return g:converted
endfunc
set charconvert=Convert()
for g:converted in [0, 1, 'x', []]
  call Try('charconvert', 'new | call writefile(["abc"], "conv") | edit ++enc=foo-bar conv')
  call Note('after', [v:charconvert_from, v:fname_in, getline(1, '$')])
  bwipe!
endfor
call writefile(g:out, g:result)
qa!
"""


def rows(binary: Path, directory: Path, tag: str) -> list[str]:
    script, result = directory / "probe.vim", directory / tag
    script.write_text(PROBE)
    subprocess.run(
        [binary, "--clean", "--headless", "--cmd", f"let g:result = '{result}'", "-S", script],
        cwd=directory, env=editor_env(binary, directory), stdin=subprocess.DEVNULL, capture_output=True, timeout=120, check=False,
    )
    lines = result.read_text(errors="surrogateescape").split("\n")
    return [line for line in lines if "g:result" not in line and " result " not in line]


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory() as name:
        directory = Path(name).resolve()
        want, got = rows(Path(ORACLE), directory, "nvim"), rows(binary, directory, "rvim")
    bad = [(a, b) for a, b in zip(want, got) if a != b]
    for a, b in bad[:8]:
        print(f"nvim {a!r}\nrvim {b!r}")
    if bad or len(want) != len(got) or len(want) < 2800:
        print(f"FAIL: {len(bad)} rows differ; {len(want)} and {len(got)} rows")
        return 1
    print(f"PASS: {len(want)} rows")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
