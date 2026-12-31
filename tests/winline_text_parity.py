"""What a window draws of its lines, cell by cell, as in nvim 0.12.6.

The text of a drawn line and the text that comes between or instead of its characters: tabs with
'linebreak' and 'list', characters written out, inline virtual text, closed folds, spelling over the end
of a line, the search highlight in several windows, long lines that are scrolled sideways, composing
characters, and code that reads other lines while a line is drawn ('statuscolumn', providers, 'foldtext').

Usage: winline_text_parity.py [rvi-binary]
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
set lines=14 columns=50 noswapfile laststatus=2 noshowcmd noruler nomore
let g:out = []
syntax on
func Shot(name)
  redraw
  let ids = {}
  for row in range(1, &lines - 1)
    let text = ''
    let runs = []
    for col in range(1, &columns)
      let text .= screenstring(row, col)
      let attr = screenattr(row, col)
      let ids[attr] = get(ids, attr, len(ids))
      if !empty(runs) && runs[-1][0] == ids[attr]
        let runs[-1][1] += 1
      else
        call add(runs, [ids[attr], 1])
      endif
    endfor
    call add(g:out, printf('%s %d |%s| %s', a:name, row, text, string(runs)))
  endfor
endfunc
func Each(name, settings)
  for setting in a:settings
    exe 'setlocal ' . setting
    call Shot(a:name . ' ' . setting)
  endfor
endfunc

" Tabs, blanks, characters written out, wide and composing ones, at the edge and scrolled away.
call setline(1, ["\tone\ttwo\t\tthree  four   ", "a\x01b\x7fc\u0080d\u200be\xffg", "あいうえお\tかきくけこ", "x\u0301\u0302y\u0308\tz\u0301",
      \ "  lead\t\ttrail \t ", repeat("wide あ ", 9), repeat("word\t", 9), "nb\u00a0sp\u202fend", ''])
for g:display in ['lastline', 'lastline,uhex']
  let &display = g:display
  call Each(g:display, ['nolist', 'list listchars=tab:>-,trail:~,lead:.,nbsp:+,eol:$', 'listchars=tab:<->,multispace:abc,leadmultispace:123,extends:>,precedes:<',
      \ 'listchars=tab:>.,eol:¶,space:_', 'linebreak nolist', 'list listchars=tab:>-', 'listchars=tab:<=>,eol:$', 'nolist breakindent showbreak=++',
      \ 'nowrap nolinebreak', 'rightleft wrap', 'linebreak nowrap', 'norightleft wrap tabstop=3 vartabstop=2,9,4',
      \ 'colorcolumn=5,20 cursorcolumn cursorline', 'number relativenumber signcolumn=yes'])
  setlocal nonumber norelativenumber signcolumn& colorcolumn& cursorcolumn& cursorline& vartabstop& tabstop& showbreak& breakindent& linebreak& listchars&
endfor
setlocal nowrap
for g:col in [1, 2, 7, 8, 9, 30]
  for g:list in ['nolist', 'list listchars=tab:>-,precedes:<,extends:>,leadmultispace:12']
    exe 'setlocal ' . g:list
    call winrestview({'topline': 1, 'lnum': 6, 'col': 40, 'leftcol': g:col})
    call Shot('leftcol ' . g:col . g:list)
  endfor
endfor
setlocal wrap& list& listchars&

" Long lines: what is held of the text grows while the line is passed.
silent %delete _
call setline(1, [repeat('0123456789', 900), repeat("ab\u0301cあ ", 1500), 'q' . repeat("\u0301", 3000) . 'r', repeat("\t", 500) . 'end', 'short'])
for g:wrap in ['nowrap', 'wrap', 'linebreak', 'nowrap nolinebreak list listchars=trail:x,precedes:<']
  exe 'setlocal ' . g:wrap
  for g:col in [1, 1020, 4096, 8990]
    for g:lnum in [1, 2, 3, 4]
      call cursor(g:lnum, g:col)
      call Shot(g:wrap . g:lnum . '-' . g:col)
    endfor
  endfor
endfor
setlocal wrap& nolist listchars&

" The search highlight in several windows, over the ends of lines, with matches and the cursor's own.
silent %delete _
call setline(1, ['foo bar foo', 'bar', 'foobar', '', 'x foo', 'あfooい', "foo\tfoo", 'bar', 'bar'])
hi CurSearch ctermbg=5
set hlsearch
for g:pat in ['foo', 'foo\nbar', '^', '$', 'o\zs', 'bar\_.\{-}bar', 'あ', 'nothing', '\(', '']
  let @/ = g:pat
  vsplit
  call cursor(6, 4)
  call matchadd('ErrorMsg', 'oo', 11)
  call matchaddpos('DiffAdd', [1, [3, 2, 3], [7, 4, 1]], -1)
  call matchadd('Conceal', 'a', 10, -1, {'conceal': '*'})
  setlocal conceallevel=2 concealcursor=n
  call Shot('search ' . g:pat)
  call setline(2, 'bar foo')
  call Shot('changed ' . g:pat)
  call setline(2, 'bar')
  nohlsearch
  call Shot('off ' . g:pat)
  set hlsearch
  only
  call clearmatches()
endfor
setlocal conceallevel=0
nohlsearch

" Closed folds: the text is a string, chunks, empty, a number, with characters written out.
func FoldText()
  return get(g:texts, v:foldstart, getline(v:foldend) . getline(1))
endfunc
let g:texts = {2: "tab\there \x01 あ" . repeat('long ', 20), 4: [['chunk ', 'ErrorMsg'], ["two\t", 'Search']], 6: '', 8: 5}
silent %delete _
setlocal foldmethod=manual foldtext=FoldText()
call setline(1, map(range(1, 12), {_, n -> 'line ' . n}))
for g:n in [2, 4, 6, 8, 10]
  exe g:n . ',' . (g:n + 1) . 'fold'
endfor
call Each('fold', ['nowrap', 'wrap number', 'rightleft', 'norightleft list foldcolumn=2', 'cursorline', 'foldtext=NoSuch()', 'foldtext=foldtext()'])
call add(g:out, string(map(range(1, 12), {_, n -> foldtextresult(n)})))
setlocal foldtext=FoldText()
call add(g:out, string(map(range(1, 12), {_, n -> foldtextresult(n)})))
normal! zE
setlocal nonumber foldcolumn=0 nocursorline nolist

" Spelling, over the end of a line too, with syntax and without.
call setline(1, ['this is a sentense. this one too', 'the the', 'word ends here an', 'an other. ', 'lower case', repeat('x', 200) . ' and', 'and mispeled', "it's  \tmispeled あ mispeled", ''])
setlocal spell spelllang=en
for g:ft in ['', 'c']
  exe 'set syntax=' . g:ft
  for g:col in [1, 12]
    call cursor(1, g:col)
    call Shot('spell ' . g:ft . g:col)
  endfor
  setlocal nowrap
  for g:col in [3, 9, 180]
    call winrestview({'topline': 1, 'lnum': 6, 'col': 190, 'leftcol': g:col})
    call Shot('spell nowrap ' . g:ft . g:col)
  endfor
  setlocal wrap
endfor
setlocal nospell

" Code that reads other lines while a line is drawn, and syntax with a pattern over lines.
func Column()
  return getline(v:lnum % 9 + 1)[0:3] . (v:virtnum ? '~' : v:lnum) . '%#Search#|%*'
endfunc
set syntax=
syntax region Error start="case" end="mispeled"
syntax match Comment "sentense" conceal cchar=S
syntax match Todo "the\n\@=" conceal
setlocal statuscolumn=%!Column()
call Each('column', ['nowrap', 'linebreak wrap', 'conceallevel=1 concealcursor=n', 'conceallevel=2', 'conceallevel=3', 'conceallevel=0', 'synmaxcol=6'])
setlocal statuscolumn= synmaxcol&
lua << EOF
local ns = vim.api.nvim_create_namespace('drawn')
vim.api.nvim_set_decoration_provider(ns, {
  on_win = function() return true end,
  on_line = function(_, _, buf, row)
    local lines = vim.api.nvim_buf_get_lines(buf, 0, -1, false)
    vim.api.nvim_buf_set_extmark(buf, ns, row, 0, {ephemeral = true, end_col = math.min(3, #lines[row + 1]), hl_group = 'Search'})
  end,
})
EOF
call Each('provider', ['nowrap', 'wrap nolinebreak'])
lua vim.api.nvim_set_decoration_provider(vim.api.nvim_create_namespace('drawn'), {})

" Inline text: before, between and behind the characters, scrolled away, wrapped, replaced and combined.
silent %delete _
call setline(1, ['some text to draw', repeat('wrapped ', 15), "a\tb", '', 'last'])
lua << EOF
local ns = vim.api.nvim_create_namespace('inline')
local put = function(row, col, chunks, mode)
  vim.api.nvim_buf_set_extmark(0, ns, row, col, {virt_text = chunks, virt_text_pos = 'inline', hl_mode = mode})
end
put(0, 0, {{'<first あ>', 'ErrorMsg'}, {'', 'Search'}, {'\t.', 'Search'}})
put(0, 5, {{'mid\1dle'}}, 'combine')
put(0, 17, {{'end', 'DiffAdd'}}, 'replace')
put(1, 48, {{'at the edge', 'DiffAdd'}, {'あああ', 'Search'}}, 'blend')
put(2, 1, {{'x', 'Search'}})
put(3, 0, {{'alone', 'Search'}})
put(4, 2, {{string.rep('long ', 30), 'Search'}})
EOF
call Each('inline', ['wrap', 'linebreak', 'list listchars=tab:>-,eol:$', 'nolinebreak nowrap', 'cursorline'])
for g:col in [1, 4, 9, 10, 11, 60]
  call winrestview({'topline': 1, 'lnum': 2, 'col': 100, 'leftcol': g:col})
  call Shot('inline leftcol ' . g:col)
endfor
setlocal wrap
let @/ = 'text\|draw'
set hlsearch
call cursor(1, 3)
call Shot('inline search')

call writefile(g:out, $OUT)
qall!
"""


def answers(binary: str, home: Path) -> list[str]:
    home.mkdir()
    (home / 'probe.vim').write_text(PROBE)
    done = subprocess.run(
        [binary, '--clean', '--headless', '-i', 'NONE', '-S', str(home / 'probe.vim')],
        cwd=home, timeout=100, capture_output=True, stdin=subprocess.DEVNULL,
        env=editor_env(binary, home, OUT=str(home / 'out')))
    assert (home / 'out').exists(), f'{binary}: no answer, rc={done.returncode}: {done.stderr[-900:]}'
    return (home / 'out').read_text(errors='backslashreplace').splitlines()


def main() -> None:
    binary = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / 'target/release/rvi')
    binary = str(Path(binary).resolve())
    with tempfile.TemporaryDirectory() as directory:
        want = answers(ORACLE, Path(directory) / 'nvim')
        got = answers(binary, Path(directory) / 'rvi')
    bad = [(a, b) for a, b in zip(want, got) if a != b]
    for a, b in bad[:10]:
        print(f'nvim: {a[:600]}\nrvim: {b[:600]}\n')
    assert not bad and len(want) == len(got), f'{len(bad)} of {len(want)} lines differ, {len(got)} lines'
    print(f'winline_text_parity: OK, {len(want)} lines')


if __name__ == '__main__':
    main()
