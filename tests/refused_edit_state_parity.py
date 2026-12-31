"""An edit that undo refuses (textlock, sandbox) leaves cursor, marks and messages as nvim 0.12.6.

:s with a literal pattern stopped at the first refused line, before counting its match, so the
cursor stayed in column 1 instead of on the first non-blank. Every editing
command runs here while the text is locked, with and without :silent!.

Usage: refused_edit_state_parity.py [rvi-binary]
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
set nomore report=0 shortmess-=F
let s:text = ['    abc a', "\ta b", 'c', '  last a']
let s:commands = [
  \ 's/a/b/', 's/a/b/g', '%s/a/b/', '%s/a/b/g', 's/[a]/b/', '%s/[a]/b/g', 's/a/\r/', '%s/b\n/X/',
  \ '%s/a/b/n', 's/nomatch/b/', '%s/a/b/e', '%s/a/b/p', '%s/a/b/#', '&&', '~', '%~', 'g/a/s/a/b/', 'g/a/d',
  \ 'v/a/d', 'g/a/normal! x', 'keeppatterns %s/a/b/', 'lockmarks %s/a/b/',
  \ 'd', '%d', 'd x', 'm0', 'm$', 't.', 'co0', 'j', '%j', 'j!', '>', '%>', '<', '%<', 'sort', '%sort!', 'retab',
  \ 'retab!', 'left', '%left 3', 'right 20', 'center 20', 'put', 'put!', "put ='x'", '2put =''x''', 'k a',
  \ 'normal! x', 'normal! X', 'normal! dd', 'normal! dj', 'normal! dG', 'normal! D', 'normal! J', 'normal! 3J',
  \ 'normal! gJ', 'normal! p', 'normal! P', 'normal! ]p', 'normal! gp', 'normal! 3p', 'normal! ~', 'normal! g~~',
  \ 'normal! guu', 'normal! gUj', 'normal! g??', 'normal! rZ', 'normal! 2rZ', "normal! r\<CR>", 'normal! >>',
  \ 'normal! 3>>', 'normal! <<', 'normal! ==', 'normal! gqq', 'normal! gwj', "normal! \<C-a>", "normal! 5\<C-x>",
  \ 'normal! vjd', 'normal! Vjd', "normal! \<C-v>jd", 'normal! vjr-', 'normal! vj~', 'normal! Vj>', 'normal! vjJ',
  \ "normal! \<C-v>jIx\<Esc>", "normal! \<C-v>jAx\<Esc>", "normal! \<C-v>jcx\<Esc>", 'normal! vjp', "normal! Vjg\<C-a>",
  \ 'normal! &', 'normal! g&', 'normal! .', 'normal! u', "normal! \<C-r>", 'normal! U', 'undo', 'redo', 'undo 0',
  \ 'earlier 1', 'later 1', "normal! ix\<Esc>", "normal! ox\<Esc>", "normal! ccx\<Esc>", 'normal! !!cat', '.!cat', '%!sort',
  \ 'call setline(1, "q")', 'call append(0, "q")', 'call deletebufline("%", 1)', 'call setreg("a", "q")',
  \ 'lua vim.api.nvim_buf_set_lines(0, 0, 1, true, {"q"})', 'lua vim.api.nvim_buf_set_text(0, 0, 0, 0, 1, {"q"})',
  \ 'lua vim.api.nvim_put({"q"}, "c", true, true)', 'lua vim.api.nvim_paste("q", true, -1)', 'diffget', 'read !echo x',
  \ ]
let s:out = []
func Locked(command)
  let v:errmsg = ''
  let s:caught = ''
  try
    exe a:command
  catch
    let s:caught = v:exception
  endtry
  let s:after = [getcurpos(), mode(1)]
  return ''
endfunc
nnoremap <expr> <F2> Locked(s:lockcmd)
for s:lock in ['textlock', 'insert', 'sandbox', 'nomodifiable', 'nolock']
  for s:command in s:commands
    if s:lock =~# 'nolock\|insert' && s:command =~# '!\(cat\|sort\)\|!echo'
      continue
    endif
    for s:prefix in ['', 'silent! ']
      for s:at in [[1, 7], [2, 3], [4, 1]]
        silent! enew!
        call setline(1, s:text)
        let &ul = &ul
        call setreg('"', ['reg'], 'l')
        let @/ = 'a'
        call cursor(s:at)
        let s:lockcmd = s:prefix .. s:command
        redir => s:messages
        if s:lock ==# 'textlock'
          call feedkeys("\<F2>", 'xt')
        elseif s:lock ==# 'insert'
          autocmd InsertCharPre <buffer> ++once call Locked(s:lockcmd)
          silent! call feedkeys("iQ\<Esc>", 'xt')
        elseif s:lock ==# 'sandbox'
          sandbox call Locked(s:lockcmd)
        else
          let &l:modifiable = s:lock !=# 'nomodifiable'
          call Locked(s:lockcmd)
        endif
        redir END
        let s:state = [s:after, s:caught, v:errmsg, s:messages, getpos("'["), getpos("']"), getline(1, '$')]
        call add(s:out, substitute(s:lock .. ' ' .. s:lockcmd .. ' at ' .. string(s:at) .. ': ' .. string(s:state), '\n', '^J', 'g'))
        exe "normal! \<Esc>"
      endfor
    endfor
  endfor
endfor
call writefile(s:out, $PARITY_OUT)
qa!
"""


def run(binary: Path, tmp: Path, tag: str) -> list[str]:
    probe = tmp / "probe.vim"
    probe.write_text(PROBE, encoding="utf-8")
    out = tmp / f"{tag}.out"
    subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe)],
        env=editor_env(binary, tmp, PARITY_OUT=str(out)),
        cwd=tmp, timeout=180, check=False, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    return out.read_text(encoding="utf-8").splitlines() if out.exists() else ["<no output>"]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="parity-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want) or len(want) < 1500:
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad[:40]:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"refused_edit_state_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
