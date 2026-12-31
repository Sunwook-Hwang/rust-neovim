#!/usr/bin/env python3
"""`z=`, `:mkspell` and the `:spell*` commands against nvim: cursor, redo, undo, counts, Visual mode, messages.

Usage: spell_suggest_command_parity.py [rvi-binary]
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, without_time

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))
RUNTIME = ORACLE.parents[1] / "share/nvim/runtime"
# "timeout:" stays in force and interrupts the script when it runs out, in nvim too: only a long one here.
LINES = ["the helllo wrld ends", "  colour   helllo,recieve", "fine words only", "h\u00e9lllo na\u00efve \u65e5\u672c wrld", "", "...  ;;", "e\u0301helllo x"]
# (name, keys); every case starts from LINES with 'spell' on and the cursor at line, column.
KEYS = ("1z=", "2z=", "99z=", "z=1\r", "z=3\r", "z=\r", "z=0\r", "ve1z=", "vjz=", "v1z=", "vee1z=", "1z=u", "1z=j0.", "1z=:spellrepall\r",
        "2z=u2z=", "1z=1z=", "z=q", "$v0z=1\r", "v$1z=")
SPOTS = ((1, 1), (1, 5), (1, 8), (1, 12), (1, 20), (2, 1), (2, 13), (3, 6), (4, 1), (4, 12), (4, 16), (5, 1), (6, 3), (7, 2))
SETTINGS = ("", "set spellsuggest=fast,3", "set spellsuggest=double", "set spellsuggest=best,file:sugs", "setl nospell", "setl spelllang=",
            "set verbose=1", "set rightleft", "set lines=6", "setl nomodifiable", "set virtualedit=all")
OPTIONS = ("best", "fast", "double", "best,10", "10", "fast,double", "best,best", "0", "-1", "x", "", ",", "best,", ",best", "file:x", "file:",
           "timeout:90000", "timeout:x", "expr:f()", "best,3,file:a,expr:b()", "3x", "99999999999", "best,x", "timeout:-1", "best 3")
COMMANDS = ("spellgood zorgle", "spellgood! zorgle", "2spellgood zorgle", "spellwrong the", "spellrare the", "spellrare! the",
            "spellgood zorgle | spellundo zorgle", "spellundo zorgle", "3spellgood x", "spellgood", "mkspell", "mkspell! out words",
            "mkspell out words", "mkspell! -ascii out words", "mkspell!  -ascii   out words", "mkspell! -asciiout words", "mkspell! -ascii",
            "mkspell! words", "mkspell! out missing", "mkspell! out words words", "mkspell! $D/out $D/words", "mkspell! out wor*")

SCRIPT = r"""
func Put(...)
  let g:out += [a:000]
endfunc
func Run(cmd)
  let v:errmsg = ''
  redir => shown
  try | exe 'silent! ' . a:cmd | catch | let v:errmsg = v:exception | endtry
  redir END
  return [split(shown, "\n"), v:errmsg]
endfunc
func Go()
  let g:out = []
  let cases = json_decode(join(readfile('cases.json')))
  call writefile(['zorgle', 'blorp/!', "don't"], 'words')
  call writefile(['helllo/hallooo', 'wrld/world'], 'sugs')
  set nomore cmdheight=2 spelllang=en
  if cases.setting isnot v:null
    for spot in cases.spots
      for keys in cases.keys
        enew! | call setline(1, cases.lines) | setl spell ma
        exe cases.setting
        call cursor(spot)
        let seen = Run('call feedkeys(' . string(keys) . ', "xt")')
        call Put(cases.setting, spot, keys, seen, getline(1, '$'), getcurpos(), mode(), &spell, getreg('.'))
        set modifiable
      endfor
    endfor
  endif
  for value in cases.options
    let seen = Run('let &spellsuggest = ' . string(value))
    call Put(value, seen, &spellsuggest, spellsuggest('helllo', 5))
  endfor
  for command in cases.commands
    for add in ['', 'one.utf-8.add,two.utf-8.add']
      enew! | setl spell | let &l:spellfile = add
      let $D = getcwd()
      let seen = Run(command)
      call Put(command, add, seen, glob('*', 0, 1), map(glob('*.add', 0, 1), 'readfile(v:val)'), spellbadword('zorgle the blorp'))
      silent! call map(glob('out*', 0, 1) + glob('*.add*', 0, 1) + glob('words.*', 0, 1), 'delete(v:val)')
    endfor
  endfor
  call writefile(split(substitute(join(map(g:out, 'json_encode(v:val)'), "\n"), '/[^" ]*/\w\+/0"', 'TMP"', 'g'), "\n"), 'out.json')
  qa!
endfunc
autocmd VimEnter * ++nested call Go()
"""


def run(binary: Path, cases: dict) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        tmp = os.path.realpath(tmp)
        (Path(tmp) / "s.vim").write_text(SCRIPT)
        (Path(tmp) / "cases.json").write_text(json.dumps(cases))
        env = editor_env(binary, VIMRUNTIME=str(RUNTIME), XDG_STATE_HOME=tmp + "/s", XDG_DATA_HOME=tmp + "/d", XDG_CONFIG_HOME=tmp + "/c")
        cmd = [str(binary), "-n", "--clean", "--headless", "--cmd", "let g:loaded_spellfile_plugin=1", "-S", "s.vim"]
        try:
            subprocess.run(cmd, env=env, cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, timeout=120)
        except subprocess.TimeoutExpired:
            return ["TIMEOUT"]
        out = Path(tmp) / "out.json"
        return [without_time(line).replace(tmp, "DIR") for line in out.read_text(errors="backslashreplace").splitlines()] if out.exists() else ["NO OUTPUT"]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "rvim").resolve()
    if not ORACLE.is_file():
        print(f"SKIP: oracle {ORACLE} missing")
        return 0
    base = {"lines": LINES, "spots": SPOTS, "keys": KEYS, "options": [], "commands": [], "setting": None}
    few = {**base, "spots": SPOTS[1:12:5], "keys": KEYS[:12:2]}
    groups = [{**(few if setting else base), "setting": setting} for setting in SETTINGS] + [{**base, "options": OPTIONS, "commands": COMMANDS}]
    fails, count = [], 0
    for cases in groups:
        got, want = run(rvi, cases), run(ORACLE, cases)
        count += max(len(got), len(want))
        if len(got) != len(want) or len(got) < 18:
            fails.append(f"FAIL {cases['setting']}: {len(got)} results, want {len(want)}: {got[-1:]}")
        fails += [f"FAIL\n  rvi ={g}\n  nvim={w}" for g, w in zip(got, want) if g != w]
    print("\n".join([*fails[:20], f"spell_suggest_command_parity: {count - len(fails)}/{count} pass"]))
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
