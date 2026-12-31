#!/usr/bin/env python3
"""'spelllang' and 'spellfile' give the same languages, words, messages and `]s` stops as nvim 0.12.6.

Covers names, regions, file names, "cjk", word lists, SpellFileMissing autocommands (also one that
deletes the buffer), 'spellcapcheck', MIDWORD characters and 'spelloptions'.
Usage: spelllang_parse_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))
RUNTIME = ORACLE.parents[1] / "share/nvim/runtime"

SCRIPT = r"""
func Try(cmd)
  let v:errmsg = ''
  redir => shown
  silent! exe a:cmd
  redir END
  return [a:cmd, split(shown, "\n"), v:errmsg]
endfunc
func State()
  let r = [&l:spelllang, &l:spellfile, &l:spellcapcheck, &l:spell]
  let files = split(execute('silent! spellinfo'), "\n")
  let r += [map(files, 'substitute(v:val, ".*/", "", "")')]
  let words = ['colour', 'color', 'zorgle', 'blimpo', "zor'gle", 'zor·gle', 'helllo', 'the', '漢字', 'plok', 'Plok']
  let r += [map(words, 'spellbadword(v:val)'), spellsuggest('zorgl', 3), spellsuggest('helllo', 3)]
  let stops = []
  for keys in [']s', '2]s', ']s', ']S', '[s', '3[s', '[S', ']r']
    let v:errmsg = ''
    exe 'silent! normal! ' . keys
    let stops += [[getcurpos()[1:2], v:errmsg]]
  endfor
  return r + [stops]
endfunc
func Go()
  let g:r = []
  call mkdir('rt/spell', 'p')
  let &rtp = getcwd() . '/rt,' . &rtp
  call writefile(['SET UTF-8', "MIDWORD '·", 'NOBREAK'], 'nb.aff')
  call writefile(['1', 'blimpo'], 'nb.dic')
  call writefile(['SET UTF-8', "MIDWORD '·"], 'mw.aff')
  call writefile(['2', "zor'gle", 'zor·gle'], 'mw.dic')
  call writefile(['/regions=us,gb', 'zorgle/1', 'blimpo/2'], 'reg')
  call writefile(['plok', 'the/!'], 'add.utf-8.add')
  call writefile(['/regions=us,gb', 'plok/1'], 'add_r.utf-8.add')
  silent mkspell! rt/spell/yy.utf-8.spl reg
  silent mkspell! rt/spell/nb.utf-8.spl nb
  silent mkspell! rt/spell/mw.utf-8.spl mw
  silent mkspell! rt/spell/yy.utf-8.add.spl add.utf-8.add
  silent mkspell! add.utf-8.add
  silent mkspell! add_r.utf-8.add
  call writefile(readfile('rt/spell/yy.utf-8.spl', 'b'), 'yy_us.utf-8.spl', 'b')
  call writefile(['no spell file'], 'bad.utf-8.spl')
  call setline(1, ['helllo wrld. the end', "  it's zorgle colour? plok", '', 'blimpo 漢字 color', 'end of. ', 'this HelloWrld zor·gle'])
  {steps}
  let temp = fnamemodify(tempname(), ':h')
  call writefile(map(g:r, 'substitute(substitute(string(v:val), getcwd(), "CWD", "g"), temp, "TEMP", "g")'), 'out')
  qa!
endfunc
autocmd VimEnter * ++nested call Go()
"""
LANGS = ["en", "en_us", "en_gb", "en_us,en_ca", "en_us,yy_gb", "yy_us,en_us", "yy_us", "yy_gb", "yy_xx", "en_xx", "en_us,mw", "yy", "nb",
         "nb,yy", "yy,nb", "mw", "mw,nb,en", "cjk", "cjk,en", "en,cjk", "EN", "En_US", "qq", "en,qq,yy", "yy_us,qq_gb", "en, yy", ",en", "en,,yy",
         "e/n", "en,a b", "CWD/yy_us.utf-8.spl", "CWD/yy_us.utf-8.spl,en_gb", "CWD/rt/spell/yy.utf-8.spl", "yy,CWD/rt/spell/yy.utf-8.spl",
         "CWD/bad.utf-8.spl", "CWD/bad.utf-8.spl,en", "CWD/none.spl,en", "x" * 90, "en," + "y" * 260, "", "de_20", "en_", "_us"]
FILES = ["CWD/add.utf-8.add", "CWD/add_r.utf-8.add", "CWD/add.utf-8.add,CWD/add_r.utf-8.add", "CWD/none.utf-8.add"]
SET = "let g:r += [Try('let &l:spelllang = \"{}\"'), Try('setl spell'), State()]"


def cases() -> dict[str, str]:
    out = {f"spelllang={lang[:40]}": SET.format(lang) for lang in LANGS}
    for file in FILES:
        for lang in ("en", "en_us", "yy_gb", "en_us,yy_gb", "nb"):
            out[f"spellfile={file} {lang}"] = f"let g:r += [Try('setl spellfile={file}')]\n" + SET.format(lang)
    out["word lists"] = SET.format("en_us") + "\n" + "\n".join(
        f"let g:r += [Try('{cmd}'), State()]" for cmd in ("spellgood! zorgle", "spellwrong! the", "spellundo! the", "setl spellfile=CWD/own.utf-8.add",
                                                         "spellgood blimpo", "spellrare plok", "spellundo blimpo", "setl spelllang=yy_us"))
    out["missing: deletes buffer"] = "autocmd SpellFileMissing * bwipe!\n" + SET.format("en,qq")
    out["missing: other window"] = "split\nautocmd SpellFileMissing * wincmd w\n" + SET.format("en,qq")
    for action in ("wincmd w", "close", "only", "setl spell"):
        for call in ("spellbadword('helllo')", "spellsuggest('helllo', 2)", "luaeval('vim.spell.check(\"helllo\")')"):
            step = f"let g:r += [Try(\"let g:got = {call.replace(chr(34), chr(92) + chr(34))}\"), g:got, winnr('$'), map(range(1, winnr('$')), 'getwinvar(v:val, \"&spell\")')]"
            out[f"nospell, missing: {action}, {call}"] = (
                f"setl nospell spelllang=en,qq\nsplit\nautocmd SpellFileMissing * {action}\n{step}\n{step}")
    out["missing: closes window"] = "split\nautocmd SpellFileMissing * close\n" + SET.format("en,qq")
    out["missing: sets spelllang"] = "autocmd SpellFileMissing * setl spelllang=yy\n" + SET.format("en,qq")
    for cap in ("", "x", "\\\\(", "[.?!]\\\\_[\\\\])\\'\\'\\\"\\\\t ]\\\\+"):
        out[f"spellcapcheck={cap}"] = SET.format("en") + f"\nlet g:r += [Try('let &l:spellcapcheck = \"{cap}\"'), State()]"
    for opt in ("camel", "noplainbuffer", "camel,noplainbuffer"):
        for wrap in ("wrapscan", "nowrapscan"):
            out[f"{opt} {wrap}"] = f"set {wrap}\nsetl spelloptions={opt}\n" + SET.format("en,mw")
    return out


def run(binary: Path, steps: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        tmp = os.path.realpath(tmp)
        (Path(tmp) / "s.vim").write_text(SCRIPT.replace("{steps}", steps.replace("CWD", tmp)))
        env = editor_env(binary, VIMRUNTIME=str(RUNTIME), XDG_STATE_HOME=tmp, XDG_DATA_HOME=tmp, XDG_CONFIG_HOME=tmp)
        cmd = [str(binary), "-n", "--clean", "--headless", "--cmd", "let g:loaded_spellfile_plugin=1", "-S", "s.vim"]
        try:
            subprocess.run(cmd, env=env, cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, timeout=120)
        except subprocess.TimeoutExpired:
            return ["TIMEOUT"]
        out = Path(tmp) / "out"
        return out.read_text(errors="replace").splitlines() if out.exists() else ["NO OUTPUT"]


def main() -> int:
    # make passes a path relative to the repo root; the binary runs with cwd=tmp.
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "rvim").resolve()
    if not ORACLE.is_file():
        print(f"SKIP: oracle {ORACLE} missing")
        return 0
    todo = cases()
    with ThreadPoolExecutor(2) as pool:
        got = list(pool.map(lambda steps: run(rvi, steps), todo.values()))
        want = list(pool.map(lambda steps: run(ORACLE, steps), todo.values()))
    fails = []
    for name, a, b in zip(todo, got, want):
        if a != b or len(b) < 3:
            line = next(((x, y) for x, y in zip(a, b) if x != y), (a[-1:], b[-1:]))
            fails.append(f"FAIL {name}:\n  rvi ={line[0]}\n  nvim={line[1]}")
    print("\n".join([*fails, f"spelllang_parse_parity: {len(todo) - len(fails)}/{len(todo)} pass"]))
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
