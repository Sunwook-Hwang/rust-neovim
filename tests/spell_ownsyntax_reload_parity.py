#!/usr/bin/env python3
"""`:set encoding=utf-8` frees the spell files: no window may keep a list that points at them.

The windows of an `:ownsyntax` block kept theirs (nvim does the same), so a word of the window's own
language became "bad" and `z=` lost its suggestions. rvim loads the languages of those windows again.
A window that shows another buffer loses its list and reports E756 until 'spell' is set, like nvim.
Usage: spell_ownsyntax_reload_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))
RUNTIME = ORACLE.parents[1] / "share/nvim/runtime"

SCRIPT = """
call mkdir('rt/spell', 'p')
call writefile(['zorgle', 'blimpo'], 'words')
let &rtp = getcwd() . '/rt,' . &rtp
silent mkspell! rt/spell/xx.utf-8.spl words
call setline(1, ['helo wrld', 'the zorgle'])
setl spell spelllang=en
{open}
call setline(1, ['helo wrld', 'the zorgle'])
setl nospell spelllang={lang}
setl spell
{then}
let tested = win_getid()
func State()
  let v:errmsg = ''
  silent! normal! gg0]s
  return string([&spell, spellbadword('zorgle'), spellbadword('the'), spellsuggest('zorgl', 2), getcurpos()[1:2], v:errmsg])
endfunc
let r = [State()]
{leave}
set encoding=utf-8
call win_gotoid(tested)
let junk = map(range(300), 'repeat("ab", v:val * 7)')
let r += [State()]
setl spell
call writefile(r + [State()], 'out')
qa!
"""
# name: (how the tested window opens, its languages, last step before the first check, step before the reload)
SAME_AS_NVIM = {
    "another buffer": ("new", "xx", "", "wincmd p"),
    "first window": ("ownsyntax vim", "xx", "", ""),
    "nospell": ("split\nownsyntax vim", "xx", "setl nospell", "wincmd p"),
}
# nvim reads freed memory here. Nothing about the window changed, so nothing about its words may.
UNCHANGED = {
    "own block": ("below split\nownsyntax vim", "xx", "", "wincmd p"),
    "own block, other tab page": ("tab split\nownsyntax vim", "xx", "", "tabprevious"),
    "own block, two languages": ("below split\nownsyntax vim", "xx,en", "", "wincmd p"),
}

# What nvim says of them before it reads that memory. It may end there: the allocator decides, on macOS anew for each boot.
FIRST = {
    "own block": "[1, ['', ''], ['the', 'bad'], ['zorgle'], [1, 1], '']",
    "own block, other tab page": "[1, ['', ''], ['the', 'bad'], ['zorgle'], [1, 1], '']",
    "own block, two languages": "[1, ['', ''], ['', ''], ['zorgle', 'zonal'], [1, 1], '']",
}


def run(binary: Path, case: tuple[str, str, str, str]) -> list[str]:
    script = SCRIPT
    for key, text in zip(("{open}", "{lang}", "{then}", "{leave}"), case):
        script = script.replace(key, text)
    with tempfile.TemporaryDirectory() as tmp:
        (Path(tmp) / "s.vim").write_text(script)
        env = editor_env(binary, VIMRUNTIME=str(RUNTIME), XDG_STATE_HOME=tmp, XDG_DATA_HOME=tmp, XDG_CONFIG_HOME=tmp)
        try:
            subprocess.run([str(binary), "-n", "--clean", "--headless", "-S", "s.vim"], env=env, cwd=tmp,
                           stdin=subprocess.DEVNULL, capture_output=True, timeout=60)
        except subprocess.TimeoutExpired:
            return ["TIMEOUT"]
        out = Path(tmp) / "out"
        return out.read_text().splitlines() if out.exists() else ["NO OUTPUT"]


def main() -> int:
    # make passes a path relative to the repo root; the binary runs with cwd=tmp.
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "rvim").resolve()
    if not ORACLE.is_file():
        print(f"SKIP: oracle {ORACLE} missing")
        return 0
    checks = [(name, run(rvi, case), run(ORACLE, case)) for name, case in SAME_AS_NVIM.items()]
    for name, case in UNCHANGED.items():
        got = run(rvi, case)
        want = run(ORACLE, case)[:1]
        if want in (["NO OUTPUT"], ["TIMEOUT"]):
            print(f"{name}: nvim ends in freed memory, rvim is compared with what it says otherwise")
            want = [FIRST[name]]
        assert want == [FIRST[name]], f"nvim says {want}"
        checks.append((name, got, want * 3))
    fails = [f"FAIL {name}: rvi={got} want={want}" for name, got, want in checks if got != want]
    print("\n".join([*fails, f"spell_ownsyntax_reload_parity: {len(checks) - len(fails)}/{len(checks)} pass"]))
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
