#!/usr/bin/env python3
"""Flag-list options ('backupcopy', 'virtualedit', 'sessionoptions', ...) match nvim 0.12.6.

Each of these options keeps a parsed flag word next to its string value (`bkc_flags` and
friends in C, `editor_globals::OptionFlags` here). The matrix sets every option through
:set / :setlocal / :setglobal / the API with good and bad values, and the effect cases
check that the word follows the string: a rejected value must leave both unchanged, and a
buffer- or window-local word must win over the global one.

Usage: option_flag_words_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PROBE = r"""
let g:out = []
func Log(what) abort
  let g:out += [a:what]
endfunc
func State(name) abort
  return string([eval('&' .. a:name), eval('&g:' .. a:name), eval('&l:' .. a:name)])
endfunc
func Try(cmd) abort
  let err = ''
  try
    exe a:cmd
  catch
    let err = v:exception
  endtry
  return err
endfunc
" option -> values: the last ones are rejected, or only accepted by some options
let s:values = {
  \ 'backupcopy': ['yes', 'auto', 'no,breaksymlink', 'yes,no', 'breaksymlink', 'bad', ''],
  \ 'tagcase': ['ignore', 'match', 'smart', 'followscs,match', 'bad', ''],
  \ 'virtualedit': ['block', 'all', 'onemore,insert', 'none', 'NONE', 'block,bad', ''],
  \ 'completeopt': ['menu', 'menuone,noselect', 'fuzzy,popup', 'menu,,bad', ''],
  \ 'belloff': ['all', 'esc,spell', 'bad', ''],
  \ 'clipboard': ['unnamed', 'unnamedplus,unnamed', 'bad', ''],
  \ 'completeitemalign': ['abbr,kind,menu', 'menu,abbr,kind', 'abbr,kind', 'bad', ''],
  \ 'display': ['uhex', 'lastline,uhex', 'truncate', 'bad', ''],
  \ 'foldopen': ['all', 'undo,search', 'bad', ''],
  \ 'jumpoptions': ['stack', 'view,clean', 'bad', ''],
  \ 'redrawdebug': ['invalid', 'bad', ''],
  \ 'spelloptions': ['camel', 'noplainbuffer', 'bad', ''],
  \ 'sessionoptions': ['buffers,curdir', 'sesdir', 'curdir,sesdir', 'bad', ''],
  \ 'viewoptions': ['cursor,folds', 'slash,unix', 'bad', ''],
  \ 'switchbuf': ['useopen', 'split,newtab', 'bad', ''],
  \ 'tabclose': ['left', 'uselast', 'left,bad', ''],
  \ 'termpastefilter': ['BS,HT', 'C0,C1', 'bad', ''],
  \ 'wildoptions': ['pum', 'fuzzy,tagfile', 'exacttext', 'bad', ''],
  \ 'breakat': [' ,;', 'a', ''],
  \ }
for s:name in sort(keys(s:values))
  for s:how in ['set', 'setlocal', 'setglobal']
    for s:value in s:values[s:name]
      let s:err = Try(s:how .. ' ' .. s:name .. '=' .. escape(s:value, ' \'))
      call Log(s:how .. ' ' .. s:name .. '=' .. s:value .. ' => ' .. State(s:name) .. ' ' .. s:err)
    endfor
    call Log(s:how .. ' ' .. s:name .. '+= => ' .. Try(s:how .. ' ' .. s:name .. '+=' .. s:values[s:name][0]) .. State(s:name))
    call Log(s:how .. ' ' .. s:name .. '-= => ' .. Try(s:how .. ' ' .. s:name .. '-=' .. s:values[s:name][0]) .. State(s:name))
  endfor
  for s:opts in [{}, {'scope': 'local'}, {'scope': 'global'}, {'scope': 'nope'}]
    for s:value in s:values[s:name] + [1, v:true]
      try
        call nvim_set_option_value(s:name, s:value, s:opts)
        let s:err = string(nvim_get_option_value(s:name, s:opts))
      catch
        let s:err = v:exception
      endtry
      call Log('api ' .. string(s:opts) .. ' ' .. s:name .. '=' .. string(s:value) .. ' => ' .. State(s:name) .. ' ' .. s:err)
    endfor
  endfor
  for s:lua in ['o', 'bo', 'wo', 'go']
    let s:err = Try('lua vim.' .. s:lua .. '.' .. s:name .. ' = "' .. s:values[s:name][0] .. '"')
    call Log('vim.' .. s:lua .. '.' .. s:name .. ' => ' .. State(s:name) .. ' ' .. matchstr(s:err, 'E\d\+:.*\|''\w\+''.*'))
  endfor
  exe 'set ' .. s:name .. '&'
  if s:name =~ '^\%(backupcopy\|tagcase\|virtualedit\|completeopt\)$'
    exe 'setlocal ' .. s:name .. '<'
  endif
  call Log(s:name .. '& => ' .. State(s:name))
endfor
call Log('unknown => ' .. Try('set nosuchflags=a') .. Try('setlocal nobackupcopy'))

" effect: 'virtualedit' global word, then the window-local word over it
call setline(1, ['abc', 'aa bb cc dd'])
func VeCol() abort
  call cursor(1, 1)
  normal! $l
  return virtcol('.') .. '/' .. col('.')
endfunc
call Log('ve default ' .. VeCol())
set virtualedit=onemore
call Log('ve onemore ' .. VeCol())
setlocal virtualedit=NONE
call Log('ve local NONE ' .. VeCol())
setlocal virtualedit=all
call Log('ve local all ' .. VeCol())
call Try('setlocal virtualedit=bad')
call Log('ve rejected ' .. VeCol())
setlocal virtualedit=
call Log('ve local empty ' .. VeCol())
set virtualedit&

" effect: 'display' uhex, 'breakat'
set display=uhex
call Log('dy uhex ' .. strtrans("a\x01") .. strdisplaywidth("\x01"))
call Try('set display=bad')
call Log('dy rejected ' .. strtrans("a\x01"))
set display&
call Log('dy default ' .. strtrans("a\x01") .. strdisplaywidth("\x01"))
vsplit
vertical resize 7
setlocal wrap linebreak nonumber signcolumn=no
for s:brk in [' ', 'b', '']
  let &breakat = s:brk
  call Log('brk ' .. s:brk .. ' ' .. string(map(range(1, 11), 'screenpos(0, 2, v:val).col')) .. nvim_win_text_height(0, {}).all)
endfor
set breakat&
only

" effect: 'backupcopy' decides whether :write keeps the inode
func Ino() abort
  return luaeval('vim.uv.fs_stat(vim.api.nvim_buf_get_name(0)).ino')
endfunc
func Kept(bkc, local) abort
  exe 'set backupcopy=' .. a:bkc
  exe 'setlocal backupcopy=' .. a:local
  let before = Ino()
  silent write!
  return a:bkc .. '|' .. a:local .. ' kept=' .. (before == Ino())
endfunc
edit! $PARITY_DIR/bkc.txt
call setline(1, 'x')
silent write!
set writebackup
for [s:g, s:l] in [['yes', ''], ['no', ''], ['no', 'yes'], ['yes', 'no']]
  call Log('bkc ' .. Kept(s:g, s:l))
endfor
set backupcopy&
setlocal backupcopy=

" effect: 'foldopen' for undo, 'jumpoptions' stack, 'switchbuf' useopen, 'tabclose'
%d
call setline(1, range(1, 9))
setlocal foldmethod=manual
for s:fdo in ['undo', 'search', 'all']
  exe 'set foldopen=' .. s:fdo
  2,5fold
  3d
  2,4fold
  call feedkeys('u', 'tx')
  call Log('fdo ' .. s:fdo .. ' undo ' .. string(map(range(1, 9), 'foldclosed(v:val)')))
  normal! zE
endfor
set foldopen&
for s:jop in ['', 'stack']
  exe 'set jumpoptions=' .. s:jop
  clearjumps
  exe "normal! 2G5G8G\<C-O>\<C-O>4G"
  call Log('jop ' .. s:jop .. ' ' .. string(map(getjumplist()[0], 'v:val.lnum')) .. getjumplist()[1])
endfor
set jumpoptions&
let s:buf = bufnr()
for s:swb in ['', 'useopen']
  exe 'set switchbuf=' .. s:swb
  new
  exe 'sbuffer ' .. s:buf
  call Log('swb ' .. s:swb .. ' wins=' .. winnr('$'))
  only!
endfor
set switchbuf&
for s:tcl in ['', 'left', 'uselast']
  exe 'set tabclose=' .. s:tcl
  tabnew | tabnew | tabnew
  tabfirst
  tabnext 3
  tabclose
  call Log('tcl ' .. s:tcl .. ' tab=' .. tabpagenr())
  tabonly!
endfor
set tabclose&

" effect: 'wildoptions' fuzzy, 'sessionoptions' and 'viewoptions'
for s:wop in ['pum', 'fuzzy']
  exe 'set wildoptions=' .. s:wop
  call Log('wop ' .. s:wop .. ' ' .. string(getcompletion('fldopn', 'option')))
endfor
set wildoptions&
for s:ssop in ['blank,buffers', 'options,winsize', 'curdir', 'sesdir']
  exe 'set sessionoptions=' .. s:ssop
  call Try('set sessionoptions=curdir,sesdir')
  exe 'mksession! ' .. $PARITY_DIR .. '/s.vim'
  let s:text = readfile($PARITY_DIR .. '/s.vim')
  call Log('ssop ' .. s:ssop .. ' ' .. string(map(filter(copy(s:text), 'v:val =~ "^set "'), 'matchstr(v:val, "^set \\zs\\a*")'))
        \ .. ' cd=' .. len(filter(copy(s:text), 'v:val =~ "^cd "'))
        \ .. ' sfile=' .. len(filter(copy(s:text), 'v:val =~ "sfile"')))
endfor
for s:vop in ['cursor', 'folds,options']
  exe 'set viewoptions=' .. s:vop
  exe 'mkview! ' .. $PARITY_DIR .. '/v.vim'
  let s:text = readfile($PARITY_DIR .. '/v.vim')
  call Log('vop ' .. s:vop .. ' lines=' .. len(filter(copy(s:text), 'v:val =~ "^\\%(setlocal\\|normal\\|keepjumps\\)"')))
endfor

" effect: 'tagcase' global word, then the buffer-local word over it
call writefile(["Foo\ta.c\t1", "foo\tb.c\t1"], $PARITY_DIR .. '/tags')
let &tags = $PARITY_DIR .. '/tags'
for [s:g, s:l] in [['match', ''], ['ignore', ''], ['ignore', 'match'], ['match', 'ignore']]
  exe 'set tagcase=' .. s:g
  exe 'setlocal tagcase=' .. s:l
  call Log('tc ' .. s:g .. '|' .. s:l .. ' ' .. string(map(taglist('^foo$'), 'v:val.name')))
endfor
let g:out += ['done']
call writefile(g:out, $PARITY_OUT)
qa!
"""


# Both sides get this runtime. Without one (a build-verify tree has only part of it)
# --clean leaves 'runtimepath' at its default and :mksession writes no line for it.
RUNTIME = ORACLE.parent.parent / "share/nvim/runtime"


def run(binary: Path, tmp: Path, tag: str) -> list[str]:
    work = tmp / tag
    work.mkdir()
    probe = tmp / "probe.vim"
    probe.write_text(PROBE, encoding="utf-8")
    out = tmp / f"{tag}.out"
    subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe)],
        env={
            "PATH": "/usr/bin:/bin", "HOME": str(tmp), "PARITY_OUT": str(out),
            "PARITY_DIR": str(work), "VIMRUNTIME": str(RUNTIME),
        },
        cwd=work, timeout=120, check=False, stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    if not out.exists():
        return ["<no output>"]
    return out.read_text(encoding="utf-8").replace(str(work), "DIR").splitlines()


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    if not rvi.is_file():
        print(f"option_flag_words_parity: missing binary {rvi}")
        return 1
    with tempfile.TemporaryDirectory() as name:
        tmp = Path(name).resolve()
        want = run(ORACLE, tmp, "nvim")
        got = run(rvi, tmp, "rvi")
    if want[-1] != "done":
        print(f"option_flag_words_parity: oracle probe did not finish: {want[-3:]}")
        return 1
    bad = [(w, g) for w, g in zip(want, got) if w != g]
    for w, g in bad[:20]:
        print(f"  nvim: {w}\n  rvim: {g}")
    print(f"option_flag_words_parity: {len(want) - len(bad)}/{len(want)} match")
    return int(bool(bad) or len(want) != len(got))


if __name__ == "__main__":
    sys.exit(main())
