#!/usr/bin/env python3
"""matchadd() hands out the same IDs as nvim 0.12.6 while windows open, move and close.

Usage: window_match_id_parity.py RVIM
"""
import pathlib
import subprocess
import sys
import tempfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ORACLE = pinned_nvim()
SCRIPT = r"""
let g:out = []
func Try(cmd) abort
  try
    call add(g:out, a:cmd .. ' -> ' .. string(eval(a:cmd)))
  catch
    call add(g:out, a:cmd .. ' !! ' .. v:exception)
  endtry
endfunc
func CloseIt(win) abort
  call add(g:out, 'in autocmd ' .. matchadd('Error', 'x', 10, -1, {'window': a:win}))
  call nvim_win_close(a:win, v:true)
  call Try('matchadd("Error", "y", 10, -1, {"window": ' .. (a:win == 0 ? 0 : 'g:victim') .. '})')
endfunc
call Try('matchadd("Error", "a")')
call Try('matchadd("Error", "a", 10, 3)')
call Try('matchadd("Error", "a", 10, 3)')
call Try('matchadd("Error", "a", 10, 1500)')
call Try('matchadd("Error", "a")')
call Try('matchadd("Error", "a", 10, 0)')
call Try('matchadd("Error", "a", 10, 2147483647)')
call Try('matchadd("NoSuchGroup", "a")')
call Try('matchadd("Error", "a")')
split
call Try('matchadd("Error", "a")')
wincmd x
call Try('matchadd("Error", "a")')
wincmd T
call Try('matchaddpos("Error", [1])')
tabclose
let g:float = nvim_open_win(0, v:false, {'relative': 'editor', 'row': 1, 'col': 1, 'width': 5, 'height': 2})
call Try('matchadd("Error", "f", 10, -1, {"window": g:float})')
call nvim_win_set_config(g:float, {'split': 'left', 'win': win_getid()})
call Try('matchadd("Error", "f", 10, -1, {"window": g:float})')
call Try('win_execute(g:float, "echo matchadd(\"Error\", \"g\")")')
let s = getmatches(g:float)
call clearmatches(g:float)
call Try('setmatches(' .. string(s) .. ', g:float)')
call Try('matchadd("Error", "h", 10, -1, {"window": g:float})')
for s:event in ['WinEnter', 'WinLeave', 'BufWinEnter', 'WinNew']
  silent! only!
  vsplit
  let g:victim = win_getid(2)
  exe 'autocmd ' .. s:event .. ' * ++once call CloseIt(g:victim)'
  try
    exe {'WinEnter': 'wincmd w', 'WinLeave': 'wincmd w', 'BufWinEnter': 'enew', 'WinNew': 'split'}[s:event]
  catch
    call add(g:out, v:exception)
  endtry
  autocmd!
  call add(g:out, s:event .. ' ' .. winnr('$') .. ' ' .. string(getmatches()))
  new
  call Try('matchadd("Error", "n")')
endfor
only!
for i in range(60)
  split
  call add(g:out, matchadd('Error', 'z', 10, i % 3 ? -1 : 1000 + i))
endfor
only!
call Try('matchadd("Error", "z")')
call writefile(g:out + ['done'], $OUT)
qall!
"""


def run(binary, tmp, name):
    home = pathlib.Path(tmp, name)
    home.mkdir()
    script, out = home / "t.vim", home / "out"
    script.write_text(SCRIPT)
    subprocess.run(
        [binary, "-n", "--clean", "--headless", "-S", str(script)],
        env=editor_env(binary, home, OUT=str(out)),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        timeout=120,
        check=False,
    )
    return out.read_text().splitlines() if out.exists() else ["no output"]


def main():
    with tempfile.TemporaryDirectory() as tmp:
        want, got = run(ORACLE, tmp, "nvim"), run(sys.argv[1], tmp, "rvim")
    if want[-1] != "done":
        print(f"window_match_id_parity: the oracle did not finish: {want[-1]}")
        return 1
    for w, g in zip(want, got):
        if w != g:
            print(f"  nvim: {w}\n  rvim: {g}")
    print(f"window_match_id_parity: {len(got)} lines, nvim {len(want)}, same: {want == got}")
    return int(want != got)


if __name__ == "__main__":
    sys.exit(main())
