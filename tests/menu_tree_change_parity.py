"""The menu tree under every way to change it, as in nvim 0.12.6.

Errors of :menu, :unmenu, :menu enable, :emenu, :popup and what they leave behind, the place of a new
menu, translated names, completion, menu_info() and menu_get(), and changes that user code makes while
a menu is shown or runs. listing_prompt_event_parity.py changes one while it is listed.

Usage: menu_tree_change_parity.py [rvi-binary]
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
set lines=24 columns=80 noswapfile mouse=a
silent! unmenu *
silent! unmenu! *
silent! tlunmenu *
func Tree()
  return string(menu_get(''))
endfunc
func Do(commands)
  for command in a:commands
    let v:errmsg = ''
    let text = ''
    try
      let text = execute(command)
      let error = v:errmsg
    catch
      let error = v:exception
    endtry
    call add(g:out, join([command, error, text, Tree()], ' | '))
  endfor
endfunc

" Errors, and the empty submenus that must not stay.
call Do(['nmenu Top x', 'nmenu A.B.C.- x', 'nmenu A.-S-.C x', 'nmenu A.B.&\	x y', 'nmenu .A x', 'nmenu A. x',
      \ 'nmenu A.B one', 'nmenu A x', 'nmenu A.B.C x', 'nmenu A.New.B.&\	k x', 'nunmenu A.B extra',
      \ 'vunmenu A.B', 'vunmenu A', 'nunmenu A.B.C', 'nunmenu A.C', 'nunmenu Z', 'nunmenu *foo',
      \ 'nmenu enable A.B.C', 'nmenu disable Z', 'nmenu disable A.B x', 'nmenu Z', 'vmenu A.B', 'nmenu A.B.C',
      \ 'emenu A', 'emenu A.B.C', 'emenu Z', 'emenu x A.B', 'emenu n Z.Y', 'emenu A.B.C.-', 'emenu A.B.C.-.x', 'popup A.B.C.-', 'popup A.B.C.-.x', 'popup Z',
      \ 'nunmenu A.B'])
" Modes, tips, the separate strings of :amenu, flags, the icon and the keys.
call Do(['amenu <silent> 10.20 M.All :let g:x = 1<CR>', 'tmenu M.All A\ tip', 'tmenu M.Tip only', 'imenu <script> M.All <nop>',
      \ 'nnoremenu <special> icon=a\ b\\c.png M.Icon <C-x>|', 'menu! icon=x', 'tlmenu M.T <Esc>', 'nmenu M.All <lt>x<Bar>y',
      \ 'menu disable *', 'nmenu enable M.*', 'menu disable M.All', 'imenu enable M', 'aunmenu M.All', 'tunmenu M.All', 'tlunmenu M',
      \ 'unmenu .All', 'menu', 'menu! M', 'unmenu *', 'unmenu! *', 'tlunmenu *', 'tunmenu *'])
" The place of a new menu; an item behind those of its priority; PopUp and ToolBar do not count.
call Do(['nmenu 50.10 P.x 1', 'nmenu 10.5 Q.x 1', 'nmenu 1.1 PopUp.x 1', 'nmenu 50.10 R.x 1', 'nmenu 0.0 ToolBar.x 1',
      \ '30nmenu S.x 1', 'nmenu 50.10 P.y 1', 'nmenu 50.5 P.z 1', 'nmenu 50.7 P.-sep- <nop>', 'nmenu 1.2.3.4.5.6.7.8.9.10.11.12 P.a.b.c.d.e.f.g.h.i.j.k.l 1'])
call Do(['nunmenu P.-sep-', 'nunmenu PopUp.x', 'amenu PopUp.y 2', 'vmenu disable PopUp.y', 'aunmenu PopUp', 'unmenu *', 'unmenu! *'])
" Escapes and names.
call Do(['nmenu &File\.x.&Open<Tab>C-o :e', 'nmenu File\.x.Open<Tab>other :f', 'nmenu File\.x.a\\b && 1', 'nmenu F&&G.x\&y 1',
      \ 'nmenu Ünï.あ&い 1', 'nunmenu File\.x.Open'])
call Do(['menutrans &Datei\.x Über', 'menutrans Hilfe &Help<Tab>F1', 'nmenu &Datei\.x.Hilfe 1', 'nmenu Über.Help 2', 'nmenu Datei\.x.&Help 3',
      \ 'emenu Über.Help', 'nunmenu Hilfe', 'menutrans clear'])
for g:line in ['menu ', 'menu Ü', 'menu Über.', 'emenu Über.', 'emenu ', 'emenu File\.x.', 'nmenu Über.H', 'popup F', 'emenu None.',
      \ 'nunmenu Über.', 'vunmenu ', 'menu enable F', 'nmenu 10.20 F']
  call add(g:out, g:line . string(getcompletion(g:line, 'cmdline')))
endfor
for g:line in ['', 'Über', 'Über.Help', 'Über.None', 'None', 'File\.x', 'Über.Help.x', 5, 1.5, [], v:true]
  for g:mode in ['', 'n', 'v', '!', 'a', 't', 3, []]
    try
      call add(g:out, string([g:line, g:mode, menu_info(g:line, g:mode)]))
    catch
      call add(g:out, string([g:line, g:mode, v:exception]))
    endtry
  endfor
endfor
call Do(['nmenu 3.x 1', 'nmenu 5.x 1'])
call add(g:out, string([menu_info(5, 3), menu_info('5', 3), menu_info(5)]))
call Do(['unmenu *'])

" An entry that takes its own menu away while it runs, and one that defines itself again.
let g:ran = []
nnoremenu Run.gone :call add(g:ran, 'gone')<CR>:unmenu Run<CR>:nmenu Run.new 1<CR>:call add(g:ran, 'end')<CR>
call Do(['emenu Run.gone'])
nnoremenu Run.self :nnoremenu Run.self :call add(g:ran, 'second')<lt>CR><CR>:call add(g:ran, 'first')<CR>
call Do(['emenu Run.self', 'emenu Run.self', 'emenu n Run.self', 'emenu v Run.self', '1emenu Run.self'])
call setline(1, ['one', 'two', 'three', 'four'])
vnoremenu Run.range d
call Do(['2,3emenu Run.range'])
call add(g:out, string(getline(1, '$')))
call add(g:out, string(g:ran))

" User code while the popup menu is open: an entry in front moves the selection.
unmenu *
nnoremenu 1.10 Pop.a :let g:picked = 'a'<CR>
nnoremenu 1.20 Pop.b :let g:picked = 'b'<CR>
nnoremap <expr> <F5> execute("nnoremenu 1.5 Pop.first :let g:picked = 'first'<lt>CR>")
nnoremap <expr> <F6> execute("nunmenu Pop.b")
nnoremap <expr> <F7> execute("nmenu disable Pop.a")
for g:keys in ["jj\<CR>", "j\<F5>\<CR>", "jj\<F7>\<CR>", "jjj\<F6>\<CR>", "\<CR>", "j\<Esc>"]
  let g:picked = ''
  call feedkeys(":popup Pop\<CR>" . g:keys, 'tx')
  call add(g:out, g:keys . g:picked . Tree())
endfor

call writefile(map(copy(g:out), {_, line -> substitute(line, "\n", '~', 'g')}), $OUT)
qall!
"""
# nvim reads freed memory when the menu that is shown is removed: only that the editor goes on is checked.
REMOVED = r"""
nnoremenu Pop.a.x :let g:x = 1<CR>
nnoremenu Pop.a.y :let g:x = 2<CR>
nnoremap <expr> <F5> execute('silent! unmenu Pop')
nnoremap <expr> <F6> execute('silent! nnoremenu Pop.a.z z')
for g:keys in ["j\<F5>\<CR>", "j\<F5>\<F6>j\<CR>", "\<F5>\<Esc>"]
  call feedkeys(":popup Pop.a\<CR>" . g:keys, 'tx')
endfor
call writefile(['alive', string(menu_get('', 'n')[-1].name)], $OUT)
qall!
"""


def run(binary: str, script: str) -> list[str]:
    with tempfile.TemporaryDirectory() as directory:
        home = Path(directory)
        (home / 'probe.vim').write_text(script)
        subprocess.run(
            [binary, '--clean', '--headless', '-i', 'NONE', '-S', str(home / 'probe.vim')],
            cwd=home, timeout=60, check=True, capture_output=True,
            env=editor_env(binary, home, OUT=str(home / 'out')))
        return (home / 'out').read_text(errors='backslashreplace').splitlines()


def main() -> None:
    binary = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / 'target/release/rvi')
    binary = str(Path(binary).resolve())
    want, got = run(ORACLE, PROBE), run(binary, PROBE)
    bad = [(a, b) for a, b in zip(want, got) if a != b]
    for a, b in bad[:10]:
        print(f'nvim: {a[:600]}\nrvim: {b[:600]}\n')
    assert not bad and len(want) == len(got), f'{len(bad)} of {len(want)} lines differ, {len(got)} lines'
    alive = run(binary, REMOVED)
    assert alive[0] == 'alive', alive
    print(f'menu_tree_change_parity: OK, {len(want)} lines')


if __name__ == '__main__':
    main()
