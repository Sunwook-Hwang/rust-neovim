#!/usr/bin/env python3
"""nvim__inspect_cell and the attribute dictionaries match nvim 0.12.6.

Covers nvim__inspect_cell on the default grid (ascii, wide, combining and
highlighted cells, out-of-range rows/columns, bad grid handles) and on window
grids (a bordered float, then closed), plus nvim_get_hl_by_id / nvim_get_hl_by_name (rgb and
cterm, invalid ids); through Vimscript and Lua.

Usage: api_inspect_cell_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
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
func Try(label, expr) abort
  try
    let g:out += [a:label .. ' => ' .. string(eval(a:expr))]
  catch
    let g:out += [a:label .. ' !! ' .. v:exception]
  endtry
endfunc

" screen cells: ascii, wide, combining, highlighted, out of range, bad grids
set termguicolors
hi ProbeA guifg=#112233 guibg=#445566 gui=bold,underline ctermfg=3 ctermbg=4 cterm=italic
hi ProbeB guisp=#abcdef gui=undercurl blend=30
call setline(1, ['abc 漢字 e' .. nr2char(0x301) .. ' xyz', 'second'])
call matchadd('ProbeA', 'abc')
call matchadd('ProbeB', 'xyz')
call matchadd('Search', 'sec')
redraw!
for [r, c] in [[0, 0], [0, 1], [0, 4], [0, 5], [0, 6], [0, 9], [0, 13], [1, 0], [2, 0], [23, 0], [23, 79], [24, 0], [0, 80], [-1, 0], [0, -1]]
  call Try('cell ' .. r .. ',' .. c, 'nvim__inspect_cell(1, ' .. r .. ', ' .. c .. ')')
endfor
for g in [0, 2, 3, 99, -1, -5]
  call Try('grid ' .. g, 'nvim__inspect_cell(' .. g .. ', 0, 0)')
endfor
call Try('lua cell', 'luaeval("vim.api.nvim__inspect_cell(1, 0, 0)")')

" attribute dicts by id, rgb and cterm
let s:attr = synIDattr(hlID('ProbeA'), 'name')
for id in [hlID('ProbeA'), hlID('ProbeB'), hlID('Search'), hlID('Normal'), hlID('NoSuchGroup'), 0, -1, 99999]
  call Try('hl_by_id rgb ' .. id, 'nvim_get_hl_by_id(' .. id .. ', v:true)')
  call Try('hl_by_id cterm ' .. id, 'nvim_get_hl_by_id(' .. id .. ', v:false)')
endfor
for n in ['ProbeA', 'ProbeB', 'Search', 'NoSuch', '']
  call Try('hl_by_name ' .. n, 'nvim_get_hl_by_name(' .. string(n) .. ', v:true)')
endfor

" window grids: a float owns its grid
let s:fb = nvim_create_buf(v:false, v:true)
call nvim_buf_set_lines(s:fb, 0, -1, v:true, ['float 漢 text', 'row2'])
let s:fw = nvim_open_win(s:fb, v:false, {'relative': 'editor', 'row': 3, 'col': 5, 'width': 12, 'height': 2, 'border': 'single'})
call matchadd('ProbeA', 'float', 10, -1, {'window': s:fw})
redraw!
for g in range(2, 6)
  for [r, c] in [[0, 0], [1, 1], [1, 7], [3, 0], [3, 13], [4, 0], [0, 14]]
    call Try('float grid ' .. g .. ' ' .. r .. ',' .. c, 'nvim__inspect_cell(' .. g .. ', ' .. r .. ', ' .. c .. ')')
  endfor
endfor
call nvim_win_close(s:fw, v:true)
call Try('closed float grid', 'nvim__inspect_cell(2, 0, 0)')
call Try('closed float grid 4', 'nvim__inspect_cell(4, 0, 0)')
call writefile(g:out, $PROBE_OUT)
qa!
"""


def run(binary: Path, runtime: Path | None) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        probe = Path(tmp) / "probe.vim"
        probe.write_text(PROBE, encoding="utf-8")
        out = Path(tmp) / "out"
        env = editor_env(binary, PROBE_OUT=str(out))
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        proc = subprocess.run([str(binary), "--clean", "--headless", "-S", str(probe)],
                              env=env, capture_output=True, text=True, timeout=60, cwd=tmp)
        if not out.is_file():
            return [f"<exit {proc.returncode}> {proc.stderr[-300:]}"]
        return out.read_text(encoding="utf-8").splitlines()


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("api_inspect_cell_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()).resolve()
    got = run(rvi, Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime")))
    if len(got) < 60:
        print("api_inspect_cell_parity: FAIL: probe did not finish\n  " + "\n  ".join(got))
        return 1
    if not ORACLE.is_file():
        print("api_inspect_cell_parity: ok (no v0.12.6 oracle; probe ran)")
        return 0
    want = run(ORACLE, None)
    if want != got:
        diff = [f"  nvim {w!r}\n  rvi  {g!r}" for w, g in zip(want, got) if w != g]
        print(f"api_inspect_cell_parity: FAIL ({len(want)} vs {len(got)} lines)\n" + "\n".join(diff[:10]))
        return 1
    print(f"api_inspect_cell_parity: ok ({len(got)} checks match nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
