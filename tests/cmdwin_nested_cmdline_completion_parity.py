"""A ':' cmdline typed inside the cmdline window completes commands and b:/w: variables of the
cmdline window, like nvim 0.12.6; editing the cmdline window itself completes from the
previous window.

nvim's prevwin_curwin() picks the previous window only when is_in_cmdwin() (cmdwin open AND
no command line active). e371801b replaced that with cmdwin_type != 0, so a nested ':' line
completed the previous window's buffer-local commands and w:/b: variables. Found by Vim
oldtest test_ins_complete Test_compl_in_cmdwin.

Usage: cmdwin_nested_cmdline_completion_parity.py [rvi-binary]
"""


from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _nvim_oracle import pinned_nvim
from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PROBE = r"""
let g:out = []
set wildmenu wildchar=<Tab>
com! -buffer TestCommand echo 'TestCommand'
" only our own global commands: runtime plugins (netrw :Texplore ...) differ with the runtime in use
for s:c in keys(nvim_get_commands({})) | exe 'delcommand' s:c | endfor
com! TzGlobal echo 'TzGlobal'
let w:test_winvar = 'winvar'
let b:test_bufvar = 'bufvar'
" a ':' cmdline typed inside the cmdline window completes in the cmdline window's own context
com! -nargs=1 -complete=command GetInput let g:input = <q-args>
for s:k in ["q::GetInput T\<Tab>\<CR>:q\<CR>", "q::GetInput TestC\<Tab>\<CR>:q\<CR>", "q::TestC\<Tab>\<C-B>let g:input='\<End>'\<CR>:q\<CR>"]
  let g:input = ''
  call feedkeys(s:k, 'tx!')
  let g:out += [strtrans(s:k) .. ' -> ' .. g:input]
endfor
com! -nargs=1 -complete=var GetInput let g:input = <q-args>
for s:k in ["q::GetInput w:test_\<Tab>\<CR>:q\<CR>", "q::GetInput b:test_\<Tab>\<CR>:q\<CR>",
      \ "q::let g:input = string(getcompletion('b:test_', 'var') + getcompletion('w:test_', 'var') + getcompletion('TestC', 'command'))\<CR>:q\<CR>"]
  let g:input = ''
  call feedkeys(s:k, 'tx!')
  let g:out += [strtrans(s:k) .. ' -> ' .. g:input]
endfor
" while editing in the cmdline window itself, completion still uses the previous window
com! -nargs=1 -complete=command GetInput let g:input = <q-args>
for s:k in ["q:iGetInput T\<C-x>\<C-v>\<CR>", "q:iGetInput w:test_\<C-x>\<C-v>\<CR>", "q:iGetInput b:test_\<C-x>\<C-v>\<CR>"]
  if s:k =~ 'test_'
    com! -nargs=1 -complete=var GetInput let g:input = <q-args>
  endif
  let g:input = ''
  call feedkeys(s:k, 'tx!')
  let g:out += [strtrans(s:k) .. ' -> ' .. g:input]
endfor
" a tag is inserted without the kind and file that the CTRL-D list shows after it
call writefile(["main_a\tone.c\t1;\"\tf", "main_b\ttwo.c\t1;\"\tv"], 'cmdwin-tags')
set tags=cmdwin-tags
for s:keys in ["\<C-x>\<C-v>", "\<C-x>\<C-v>\<C-n>", "\<C-x>\<C-v>\<C-v>\<C-v>"]
  let g:input = ''
  call feedkeys("q:itag mai" .. s:keys .. "\<C-y>\<Cmd>let g:input = getline('.')\<CR>\<Esc>:q!\<CR>", 'tx!')
  let g:out += [strtrans(s:keys) .. ' -> ' .. strtrans(g:input)]
endfor
call writefile(g:out, $PARITY_OUT)
qa!
"""


def run(binary: Path, tmp: Path, tag: str) -> list[str]:
    probe = tmp / "probe.vim"
    probe.write_text(PROBE, encoding="utf-8")
    out = tmp / f"{tag}.out"
    subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe)],
        env=editor_env(binary, tmp, PARITY_OUT=str(out)),
        cwd=tmp, timeout=60, check=False, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    return out.read_text(encoding="utf-8").splitlines() if out.exists() else ["<no output>"]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="parity-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"cmdwin_nested_cmdline_completion_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
