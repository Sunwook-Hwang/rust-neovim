"""The menu of command-line completion stands where nvim 0.12.6 puts it, whatever window it opens over.

The menu was placed relative to the window of `q:` as if that were the window of the command line
itself: typing `:` and <Tab> in there drew a few blank rows instead of the names (#249).

Usage: cmdline_pum_place_parity.py [rvi-binary]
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
set lines=20 columns=60 wildmenu wildchar=<Tab> wildcharm=<Tab> noswapfile
for s:c in keys(nvim_get_commands({})) | exe 'delcommand' s:c | endfor
call setline(1, map(range(1, 40), '"line " .. v:val .. repeat(" word", 20)'))
func Look()
  redraw
  let p = pum_getpos()
  let rows = map(range(1, &lines), {_, r -> join(map(range(1, 24), {_, c -> screenstring(r, c)}), '')})
  let g:out += [g:name .. ' ' .. string(sort(items(p))) .. ' ' .. wildmenumode() .. ' ' .. getcmdline()] + rows
  return ''
endfunc
" What the ui2 message UI does (#252).
func CmdlineWindow()
  call nvim_open_win(nvim_create_buf(0, 1), v:false, #{relative: 'laststatus', row: 1, col: 0, width: &columns, height: 1, style: 'minimal', focusable: v:false, zindex: 200, _cmdline_offset: 0})
  redraw " nvim ends when a menu opens over a window that was never drawn
endfunc
cnoremap <F2> <Cmd>call Look()<CR>
inoremap <F2> <Cmd>call Look()<CR>
let s:over = {
      \ 'one window': '',
      \ 'split': ":split\<CR>", 'vsplit': ":rightbelow vsplit\<CR>",
      \ 'q:': 'q:', 'q/': 'q/', 'CTRL-F': ":echo 1\<C-f>", 'q: over a split': ":split\<CR>q:",
      \ 'q: right': ":rightbelow vsplit\<CR>q:",
      \ 'a window for the command line': ":call CmdlineWindow()\<CR>", 'q: with such a window': ":call CmdlineWindow()\<CR>q:",
      \ 'a float': ":call nvim_open_win(0, 1, #{relative: 'editor', row: 3, col: 9, width: 20, height: 5})\<CR>",
      \ }
let s:typed = {
      \ 'all': ":\<Tab>", 'some': ":s\<Tab>", 'third': ":s\<Tab>\<Tab>\<Tab>", 'argument': ":set fold\<Tab>",
      \ 'far right': ":echo '" .. repeat('x', 40) .. "' | set fold\<Tab>",
      \ 'long line': ":echo '" .. repeat('x', 90) .. "' | set fold\<Tab>",
      \ }
for s:options in ['', 'pumheight=4', 'cmdheight=3', 'pumborder=single']
  for [s:o, s:open] in items(s:over)
    for [s:t, s:keys] in items(s:typed)
      set pumheight& cmdheight& pumborder&
      if s:options != '' | exe 'set' s:options | endif
      let g:name = s:options .. ', ' .. s:o .. ', ' .. s:t
      call feedkeys(s:open .. s:keys .. "\<F2>\<C-c>", 'tx')
      while getcmdwintype() != '' | quit | endwhile
      silent! only! | call cursor(1, 1)
    endfor
  endfor
endfor
let g:name = 'insert mode in q:'
call feedkeys("q:ise\<C-x>\<C-v>\<F2>\<Esc>\<C-c>", 'tx')
call writefile(g:out, $PARITY_OUT)
qa!
"""
HEIGHT = 21


def run(binary: Path, tmp: Path, tag: str) -> list[str]:
    probe = tmp / "probe.vim"
    probe.write_text(PROBE, encoding="utf-8")
    out = tmp / f"{tag}.out"
    subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe)],
        env=editor_env(binary, tmp, PARITY_OUT=str(out)),
        cwd=tmp, timeout=120, check=False, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    lines = out.read_text(encoding="utf-8").splitlines() if out.exists() else ["<no output>"]
    return ["\n    ".join(lines[i : i + HEIGHT]) for i in range(0, len(lines), HEIGHT)]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="parity-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        bad.append((f"{len(got)} screens", f"{len(want)} screens"))
    for g, w in bad[:3]:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"cmdline_pum_place_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} screens match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
