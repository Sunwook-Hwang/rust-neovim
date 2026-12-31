#!/usr/bin/env python3
"""In a 'fileformat=mac' buffer a CR is shown as ^J (strtrans, ga/:ascii, messages, :registers), like nvim 0.12.6.

nvim's transchar()/transchar_byte() map CAR -> NL when curbuf is EOL_MAC (in a mac buffer the
NL byte stands for a CR). rvim's message::translated() hardcoded mac=false, so every message
path (strtrans(), :ascii/ga, :echo, :registers, ...) printed ^M. Found by Vim oldtest test_ga.

Usage: ff_mac_transchar_parity.py [rvi-binary]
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
for ff in ['unix', 'dos', 'mac']
  enew!
  let &l:fileformat = ff
  call setline(1, "a\rb\nc\x01")
  let g:out += [ff .. ' strtrans ' .. strtrans("x\ry\nz\x01")]
  call cursor(1, 2)
  let g:out += [ff .. ' ga ' .. execute('ascii')]
  call cursor(1, 4)
  let g:out += [ff .. ' ga2 ' .. execute('norm! ga')]
  let g:out += [ff .. ' echo ' .. execute('echo "p\rq"')]
  call setreg('a', "r\rs")
  let g:out += [ff .. ' reg ' .. execute('registers a')]
  let g:out += [ff .. ' list ' .. execute('1list')]
  let g:out += [ff .. ' print ' .. execute('1print')]
  redraw!
  let g:out += [ff .. ' screen ' .. join(map(range(1, 6), 'screenstring(1, v:val)'), '')]
  let g:out += [ff .. ' keytrans ' .. keytrans("\r")]
  let g:out += [ff .. ' getcharstr ' .. strtrans(nr2char(13))]
  for s:dy in ['', 'uhex']
    let &display = s:dy
    redraw!
    let s:tag = ff .. ' dy=' .. s:dy
    let g:out += [s:tag .. ' screen ' .. join(map(range(1, 14), 'screenstring(1, v:val)'), '')]
    let g:out += [s:tag .. ' strtrans ' .. strtrans("\r\n\x80\t")]
    let g:out += [s:tag .. ' stl ' .. string(nvim_eval_statusline("%b %B %{\"x\\ry\"}", {}))]
    let g:out += [s:tag .. ' ga ' .. execute('ascii')]
    let g:out += [s:tag .. ' reg ' .. execute('registers a')]
    let g:out += [s:tag .. ' echomsg ' .. execute('echomsg "p\rq"')]
  endfor
  set display&
  call cursor(1, 2)
  let g:out += [ff .. ' stl cr ' .. nvim_eval_statusline('%b %B', {}).str]
  setlocal list
  redraw!
  let g:out += [ff .. ' list screen ' .. join(map(range(1, 10), 'screenstring(1, v:val)'), '')]
  setlocal nolist binary
  redraw!
  let g:out += [ff .. ' binary screen ' .. join(map(range(1, 6), 'screenstring(1, v:val)'), '')]
  let g:out += [ff .. ' binary ' .. strtrans("\r") .. ' ' .. execute('ascii')]
  setlocal nobinary
  " A window shows its own buffer's format, messages and strtrans() the current buffer's.
  new
  setlocal fileformat=unix
  call setline(1, "u\rv")
  redraw!
  let s:row = win_screenpos(winnr('#'))[0]
  let g:out += [ff .. ' split ' .. join(map(range(1, 6), 'screenstring(1, v:val)'), '') .. ' '
        \ .. join(map(range(1, 6), 'screenstring(s:row, v:val)'), '') .. ' ' .. strtrans("\r")]
  bwipe!
  for s:cmd in ["norm! \"\rp", "put \r", "let @\r = 1", "set langmap=\ra", "set langmap=\r", "set listchars=\r:x", "nosuch\r", "e a\rb"]
    try
      exe s:cmd
      let g:out += [ff .. ' cmd ok ' .. strtrans(s:cmd)]
    catch
      let g:out += [ff .. ' err ' .. v:exception]
    endtry
  endfor
  set langmap&
  let g:out += [ff .. ' ls ' .. execute('file')]
  let &l:fileformat = ff
  let g:out += [ff .. ' map ' .. execute("nnoremap <buffer> x a\<C-V>\rb | nmap <buffer> x")]
  let g:out += [ff .. ' fold ' .. strtrans(getline(1))]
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
    return out.read_bytes().decode("utf-8", "replace").rstrip("\n").split("\n") if out.exists() else ["<no output>"]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="ffmac-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad:
        print(f"FAIL\n  rvi:  {g!r}\n  nvim: {w!r}")
    print(f"ff_mac_transchar_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
