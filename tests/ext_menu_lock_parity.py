"""No menu and no lock is left behind: Insert mode works after every completion, as in nvim 0.12.6.

An external command line and menu (GUIs, message plugins) are shown an empty menu when CTRL-D finds
nothing. It was never taken down, and every `i`, `a` and `o` failed with E565 from then on (#275).
The same is checked for each way to open a menu, each way to leave it, and each callback that runs
under the text lock and fails.

Usage: ext_menu_lock_parity.py [rvi-binary]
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
set lines=20 columns=60 noswapfile bufhidden=wipe wildcharm=<Tab> wildignorecase
au BufNew * call setbufvar(+expand('<abuf>'), '&bufhidden', 'wipe')
for s:c in keys(nvim_get_commands({})) | exe 'delcommand' s:c | endfor
lua << EOF
EV, NS = {}, vim.api.nvim_create_namespace('menus')
function Attach(options)
  vim.ui_attach(NS, options, function(event, ...)
    if event:match('^popup') or event:match('^wildmenu') or event == 'cmdline_hide' then
      EV[#EV + 1] = event .. ' ' .. vim.json.encode({...}):sub(1, 90)
    end
  end)
end
EOF
func Fail(...)
  call add(g:called, 'called')
  throw 'broken'
endfunc
func Empty(findstart, base)
  return a:findstart ? 0 : []
endfunc
func Insert(name)
  " What the case did, then two inserts: the first may still take a menu down.
  let events = luaeval('EV') | lua EV = {}
  let line = [a:name, mode(1), pumvisible(), string(events), string(g:called)]
  let g:called = []
  for i in range(2)
    let v:errmsg = ''
    enew!
    call feedkeys("ix\<Esc>ay\<Esc>oz\<Esc>", 'tx')
    let line += [string(getline(1, '$')), v:errmsg]
  endfor
  let events = luaeval('EV') | lua EV = {}
  call add(g:out, join(line + [string(events)], ' | '))
endfunc
func Case(name, keys)
  enew!
  call setline(1, ['some words to change', ''])
  let v:errmsg = ''
  silent! call feedkeys(a:keys, 'tx')
  while getcmdwintype() != '' | quit | endwhile
  call Insert(a:name)
endfunc
let g:called = []

let s:uis = {
      \ 'none': '', 'cmdline': 'ext_cmdline=true', 'menu': 'ext_popupmenu=true', 'wildmenu': 'ext_wildmenu=true',
      \ 'cmdline and menu': 'ext_cmdline=true, ext_popupmenu=true',
      \ 'messages': 'ext_messages=true, ext_cmdline=true, ext_popupmenu=true',
      \ }
let s:typed = {'no match': ':b zz', 'no file': ':e /none/a', 'no value': ':set lcs=x', 'no command': ':zz', 'nothing': ':zz ',
      \ 'one': ':set foldmeth', 'some': ':set fold', 'search': '/zz'}
let s:open = {'^D': "\<C-d>", '^D^D': "\<C-d>\<C-d>", 'Tab': "\<Tab>", 'Tab^D': "\<Tab>\<C-d>", '^D Tab': "\<C-d>\<Tab>", '^L': "\<C-l>",
      \ '^A': "\<C-a>", 'S-Tab': "\<S-Tab>"}
let s:leave = {'Esc': "\<Esc>", '^C': "\<C-c>", 'BS': "\<BS>\<Esc>", 'x': "x\<Esc>", '^U': "\<C-u>\<Esc>", '^E': "\<C-e>\<Esc>",
      \ '^Y': "\<C-y>\<Esc>", '^F': "\<C-f>\<Esc>", '^R=': "\<C-r>=1\<CR>\<Esc>", 'Left': "\<Left>\<Esc>"}
for [s:u, s:options] in sort(items(s:uis))
  if s:options != '' | exe 'lua Attach({' .. s:options .. '})' | endif
  for s:wild in ['wildmenu wildmode=full', 'nowildmenu wildmode=list:longest,full', 'wildmenu wildmode=noselect:lastused,full wildoptions=pum,fuzzy']
    " Without a UI that takes both the command line and the menu, one setting is enough.
    if s:u !~ 'and menu\|messages' && s:wild !~ '=full$' | continue | endif
    set wildoptions&
    exe 'set' s:wild
    for [s:t, s:text] in sort(items(s:typed))
      for [s:o, s:keys] in sort(items(s:open))
        " All ways to leave for the menus without entries, two for the others.
        for [s:l, s:end] in sort(items(s:leave))
          if s:t !~ '^no ' && s:l !~ 'Esc\|x' | continue | endif
          call Case(join([s:u, s:wild, s:t, s:o, s:l], ', '), s:text .. s:keys .. s:end)
        endfor
      endfor
    endfor
  endfor

  " Insert mode completion that finds nothing or fails.
  for s:function in ['Empty', 'Fail', 'Missing']
    exe 'set completefunc=' .. s:function 'omnifunc=' .. s:function 'thesaurusfunc=' .. s:function
    for s:keys in ["\<C-x>\<C-u>", "\<C-x>\<C-o>", "\<C-x>\<C-t>", "\<C-x>\<C-f>", "\<C-x>\<C-]>", "\<C-x>\<C-k>", "\<C-x>s", "\<C-n>", "\<C-x>\<C-l>"]
      call Case(join([s:u, s:function, strtrans(s:keys)], ', '), 'ozz' .. s:keys .. "\<Esc>")
    endfor
  endfor
  set completefunc& omnifunc& thesaurusfunc&

  " Callbacks under the text lock that fail.
  for [s:n, s:set, s:keys] in [
        \ ['formatexpr', 'setlocal formatexpr=Fail()', 'gqq'],
        \ ['indentexpr', 'setlocal indentexpr=Fail()', '=='],
        \ ['foldexpr', 'setlocal foldmethod=expr foldexpr=Fail()', 'zx'],
        \ ['foldtext', 'setlocal foldmethod=manual foldtext=Fail()', "zfj:redraw!\<CR>"],
        \ ['includeexpr', 'setlocal includeexpr=Fail()', 'gf'],
        \ ['operatorfunc', 'set operatorfunc=Fail', 'g@@'],
        \ ['findfunc', 'set findfunc=Fail', ":find zz\<Tab>\<Esc>"],
        \ ['tagfunc', 'set tagfunc=Fail', "\<C-]>"],
        \ ['quickfixtextfunc', 'set quickfixtextfunc=Fail', ":call setqflist([{'text': 'a'}])\<CR>"],
        \ ['statusline', 'setlocal statusline=%{Fail()}', ":redraw!\<CR>"],
        \ [':s with an expression', '', ":s/o/\\=Fail()/g\<CR>"],
        \ [':s, sandbox', '', ":s/o/\\=execute('normal ix')/g\<CR>"],
        \ ['^R= that fails', '', ":\<C-r>=Fail()\<CR>\<Esc>"],
        \ ['^\e that fails', '', ":\<C-\>eFail()\<CR>\<Esc>"],
        \ ['"= that fails', '', "\"=Fail()\<CR>p"],
        \ ['<expr> map', 'nnoremap <expr> Q Fail()', 'Q'],
        \ ['<expr> map in the command line', 'cnoremap <expr> Q Fail()', ":Q\<Esc>"],
        \ ['<expr> abbreviation', 'inoreabbrev <expr> QQ Fail()', "oQQ \<Esc>"],
        \ ['TextYankPost', 'au Locks TextYankPost * call Fail()', 'yy'],
        \ ['InsertCharPre', 'au Locks InsertCharPre * call Fail()', "ox\<Esc>"],
        \ ['CompleteChanged', 'au Locks CompleteChanged * call Fail()', "osome\<C-n>\<C-n>\<Esc>"],
        \ ['CmdlineChanged', 'au Locks CmdlineChanged * call Fail()', ":zz\<C-d>\<Esc>"],
        \ ]
    augroup Locks | au! | augroup END
    try
      enew!
      call setline(1, ['some words to change', 'so'])
      exe s:set
      silent! call feedkeys(s:keys, 'tx')
    catch
      call add(g:called, v:exception)
    endtry
    au! Locks
    set operatorfunc& findfunc& tagfunc& quickfixtextfunc& statusline& formatexpr& indentexpr& foldexpr& foldtext& foldmethod& includeexpr&
    silent! nunmap Q
    silent! cunmap Q
    silent! iunabbrev QQ
    call Insert(s:u .. ', ' .. s:n)
  endfor
  if s:options != '' | exe 'lua vim.ui_detach(NS)' | endif
endfor
call writefile(g:out, $PARITY_OUT)
qa!
"""


def run(binary: Path, tmp: Path, tag: str) -> list[str]:
    probe = tmp / "probe.vim"
    probe.write_text(PROBE, encoding="utf-8")
    out = tmp / f"{tag}.out"
    work = tmp / tag
    work.mkdir()
    env = editor_env(binary, work, PARITY_OUT=str(out))
    subprocess.run(
        [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", probe],
        cwd=work, env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=240, check=False,
    )
    assert out.is_file(), f"{tag} ended before the last case"
    return out.read_text(encoding="utf-8").splitlines()


def main() -> None:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory() as tmp:
        want = run(ORACLE, Path(tmp), "nvim")
        have = run(binary, Path(tmp), "rvim")
    wrong = [(w, h) for w, h in zip(want, have) if w != h]
    for w, h in wrong[:12]:
        print(f"nvim: {w}\nrvim: {h}\n")
    assert len(want) == len(have), f"{len(want)} cases in nvim, {len(have)} in rvim"
    assert not wrong, f"{len(wrong)} of {len(want)} cases differ"
    print(f"ext_menu_lock_parity: {len(want)} cases equal")


if __name__ == "__main__":
    main()
