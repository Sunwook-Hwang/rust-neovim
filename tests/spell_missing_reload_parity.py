#!/usr/bin/env python3
"""A SpellFileMissing autocommand may free the spell files 'spelllang' already collected.

`:set encoding=utf-8` loads every spell file again. nvim keeps pointers to the freed ones in the list it
is building and crashes or loses the languages; rvim collects the list again. The autocommand and the
warning still come once per missing language. The other ways to change the window or its languages in the
autocommand, for every command that parses 'spelllang', must not reach a freed spell file (E685) either.
Usage: spell_missing_reload_parity.py [rvi-binary]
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
func Go()
  call mkdir('rt/spell', 'p')
  call writefile(['zorgle', "don't-x"], 'words')
  let &rtp = getcwd() . '/rt,' . &rtp
  silent mkspell! rt/spell/xx.utf-8.spl words
  silent mkspell! made words
  let g:seen = []
  autocmd SpellFileMissing * let g:seen += [expand('<amatch>')] | {action}
  let v:errmsg = ''
  redir => shown
  silent! let &l:spelllang = '{lang}'
  silent! setl spell
  redir END
  let junk = map(range(300), 'repeat("ab", v:val * 7)')
  let r = [g:seen, split(shown, "\\n"), v:errmsg, &l:spelllang]
  for word in ['zorgle', 'the', 'helllo', 'colour', 'color']
    let r += [spellbadword(word)]
  endfor
  let r += [spellsuggest('helllo', 2), spellsuggest('zorgl', 2)]
  call writefile(map(r, 'string(v:val)'), 'out')
  qa!
endfunc
autocmd VimEnter * ++nested call Go()
"""
FREES = "set encoding=utf-8"
MAKES = "call rename('made.utf-8.spl', 'rt/spell/' . expand('<amatch>') . '.utf-8.spl')"
LANGS = ("en,qq", "xx,en,qq", "qq,en", "en_us,qq", "qq,en_us,ww,xx", "en,qq_us", "en_xx,qq,ww", "qq,qq", "cjk,en,qq", "qq")

NESTED = """
func Go()
  let g:seen = []
  call setline(1, ['the helllo wrld', 'colour helllo'])
  split | setl spell spelllang=en | wincmd w
  autocmd SpellFileMissing * ++nested let g:seen += [expand('<amatch>')] | {action}
  let v:errmsg = ''
  redir => shown
  silent! let &l:spelllang = 'en,qq,en_us'
  silent! {trigger}
  redir END
  let r = [g:seen, split(shown, "\\n"), v:errmsg, winnr('$'), &spell, &l:spelllang]
  autocmd! SpellFileMissing
  let junk = map(range(300), 'repeat("ab", v:val * 7)')
  redraw!
  for w in range(1, winnr('$'))
    let r += [win_execute(win_getid(w), 'echo spellbadword("helllo") spellbadword("colour") &spell &l:spelllang')]
  endfor
  let r += [spellsuggest('helllo', 2)]
  call writefile(map(r, 'string(v:val)'), 'out')
  qa!
endfunc
autocmd VimEnter * ++nested call Go()
"""
TRIGGERS = ("setl spell | norm! ]s1z=", "call spellbadword('helllo')", "call spellsuggest('helllo', 2)",
            "lua vim.spell.check('helllo')")
# `True`: frees the spell files, so nvim is no oracle.
ACTIONS = (("set encoding=utf-8", True), ("setl spelllang=en", False), ("set spelllang=en,rr", False),
           ("setl spelllang=en | set encoding=utf-8", True), ("ownsyntax c", False),
           ("ownsyntax c | set encoding=utf-8", True), ("ownsyntax c | setl spell spelllang=en", False), ("close!", False),
           ("close! | set encoding=utf-8", True), ("only!", False), ("wincmd w | set encoding=utf-8", True),
           ("new | set encoding=utf-8", True), ("setl nospell", False), ("bwipe!", False),
           ("setl spellfile=own.utf-8.add | spellgood zorgle", False), ("tabnew | tabonly! | set encoding=utf-8", True))


def run(binary: Path, action: str, lang: str) -> list[str]:
    return edit(binary, SCRIPT.replace("{action}", action).replace("{lang}", lang))


def edit(binary: Path, script: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        (Path(tmp) / "s.vim").write_text(script)
        env = editor_env(binary, VIMRUNTIME=str(RUNTIME), XDG_STATE_HOME=tmp, XDG_DATA_HOME=tmp, XDG_CONFIG_HOME=tmp)
        cmd = [str(binary), "-n", "--clean", "--headless", "--cmd", "let g:loaded_spellfile_plugin=1", "-S", "s.vim"]
        try:
            subprocess.run(cmd, env=env, cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, timeout=60)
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
    fails, count = [], 0
    for lang in LANGS:
        # An autocommand that frees nothing gives the wanted result of the one that does.
        for name, action, same in (("plain", "let g:x = 1", "let g:x = 1"), ("frees", FREES, "let g:x = 1"),
                                   ("makes", MAKES, MAKES), ("makes and frees", f"{MAKES} | {FREES}", MAKES)):
            got, want = run(rvi, action, lang), run(ORACLE, same, lang)
            count += 1
            if got != want or len(got) < 5:
                fails.append(f"FAIL {lang} {name}: rvi={got} want={want}")
    for action, frees in ACTIONS:
        for trigger in TRIGGERS:
            script = NESTED.replace("{action}", action).replace("{trigger}", trigger)
            got = edit(rvi, script)
            want = got if frees else edit(ORACLE, script)
            count += 1
            if got != want or len(got) < 5 or "E685" in "".join(got):
                fails.append(f"FAIL {action} in {trigger}: rvi={got} want={want}")
    print("\n".join([*fails, f"spell_missing_reload_parity: {count - len(fails)}/{count} pass"]))
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
