#!/usr/bin/env python3
"""Menu path walks match nvim 0.12.6, results and errors.

Covers every walker over a dotted menu path: menu_info(), menu_get(), :menu
listing, :menu enable/disable (incl. '*'), :unmenu, :emenu, :popup lookup
errors and menu-name completion; escaped dots/spaces, CTRL-V escapes,
multibyte names and :menutranslate names.

Usage: menu_path_walk_parity.py [rvi-binary]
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
func Try(cmd) abort
  try
    let r = execute(a:cmd)
    let g:out += [a:cmd .. ' => ' .. string(split(r, "\n"))]
  catch
    let g:out += [a:cmd .. ' !! ' .. v:exception]
  endtry
endfunc
func Info(name, ...) abort
  let i = a:0 ? menu_info(a:name, a:1) : menu_info(a:name)
  let g:out += ['info ' .. a:name .. ' ' .. string(sort(items(i)))]
endfunc
menutranslate &Edit &Bearbeiten
menu 10.10 Top.Sub\.Dot.item :let g:ran = 'item'<CR>
menu Top.A\ B.c :let g:ran = 'c'<CR>
menu Top.Run :let g:ran = 'run'<CR>
execute "menu Top.Ctrl\<C-V>.V.leaf :let g:ran = 'leaf'<CR>"
menu Ünï.cödé :let g:ran = 'mb'<CR>
menu &Edit.Undo u
nmenu PopUp.Pick :let g:ran = 'pick'<CR>
call Info('')
call Info('Top')
call Info('Top.Sub\.Dot')
call Info('Top.Sub\.Dot.item')
call Info('Top.A\ B.c')
call Info('Ünï.cödé')
call Info('Bearbeiten.Undo')
call Info('Edit.Undo')
call Info('Top.Nope')
call Info('Nope')
call Info('Top.Run', 'i')
call Info('Top.Run.', 'n')
let g:out += ['get ' .. string(menu_get(''))]
let g:out += ['getTop ' .. string(menu_get('Top'))]
call Try("call menu_get('Top.Nope')")
call Try("call menu_get('Top.Run.x')")
call Try('menu Top')
call Try('nmenu Top.Sub\.Dot')
call Try('menu Nope')
call Try('menu Top.Run.x')
call Try('menu disable Top.Sub\.Dot.item')
call Info('Top.Sub\.Dot.item')
call Try('menu disable Top.Nope')
call Try('menu disable Top.Run.x')
call Try('menu enable *')
call Info('Top.Sub\.Dot.item')
call Try('menu disable Top.*')
call Info('Top.Run')
call Try('menu enable Top..Run')
call Try('menu enable')
for p in ['Top.Sub\.Dot.item', 'Top.A\ B.c', 'Top.Run', 'Ünï.cödé', 'Bearbeiten.Undo', 'Top', 'Top.Nope', 'Nope.x', 'Top.Run.x', 'n Top.Run', "Top.Ctrl\<C-V>.V.leaf"]
  let g:ran = ''
  call Try('emenu ' .. p)
  let g:out += ['ran ' .. g:ran]
endfor
call Try('popup Nope')
call Try('popup Top.Run')
call Try('popup Top.Nope.x')
let g:out += ['cmp ' .. string(getcompletion('Top.', 'menu'))]
let g:out += ['cmpDot ' .. string(getcompletion('Top.Sub\.Dot.', 'menu'))]
let g:out += ['cmpRoot ' .. string(getcompletion('', 'menu'))]
let g:out += ['cmpBad ' .. string(getcompletion('Top.Run.', 'menu'))]
call Try('unmenu Top.A\ B.c')
call Try('unmenu Top.Nope')
call Try('unmenu Top.Run.x')
call Try('nunmenu PopUp')
let g:out += ['after ' .. string(menu_get(''))]
call Try('unmenu *')
let g:out += ['empty ' .. string(menu_get(''))]
call writefile(g:out, $PROBE_OUT)
qa!
"""


def run(binary: Path, runtime: Path | None) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = Path(tmp)
        probe = tmp_path / "probe.vim"
        probe.write_text(PROBE, encoding="utf-8")
        out = tmp_path / "out"
        env = editor_env(binary, PROBE_OUT=str(out))
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        proc = subprocess.run([str(binary), "--clean", "--headless", "-S", str(probe)],
                              env=env, capture_output=True, text=True, timeout=60)
        if not out.is_file():
            return [f"<exit {proc.returncode}> {proc.stderr[-300:]}"]
        return out.read_text(encoding="utf-8").splitlines()


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("menu_path_walk_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()
    got = run(rvi, Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime")))
    if len(got) < 40:
        print("menu_path_walk_parity: FAIL: probe did not finish\n  " + "\n  ".join(got))
        return 1
    if not ORACLE.is_file():
        print("menu_path_walk_parity: ok (no v0.12.6 oracle; probe ran)")
        return 0
    want = run(ORACLE, None)
    if want != got:
        diff = [f"  nvim {w!r}\n  rvi  {g!r}" for w, g in zip(want, got) if w != g]
        print(f"menu_path_walk_parity: FAIL ({len(want)} vs {len(got)} lines)\n" + "\n".join(diff[:10]))
        return 1
    print(f"menu_path_walk_parity: ok ({len(got)} checks match nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
