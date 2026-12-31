#!/usr/bin/env python3
"""`zg` without 'spellfile' in a window with its own syntax block adds the word (s3-stor finding).

After `:ownsyntax` the window has its own 'spelllang' string. The default 'spellfile' name was cut
out with the distance between that string and the buffer's: the editor aborted, or reported E764.
Usage: spell_ownsyntax_wordlist_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))
RUNTIME = ORACLE.parents[1] / "share/nvim/runtime"

CASES = {
    "buffer block": "setl spell spelllang=en",
    "buffer block, region": "setl spell spelllang=en_us",
    "buffer block, two languages": "setl spell spelllang=en,en_gb",
    "own block": "ownsyntax vim\nsetl spell spelllang=en",
    "own block, two languages": "ownsyntax vim\nsetl spell spelllang=en,en_gb",
    "own block, spellfile set": "ownsyntax vim\nsetl spell spelllang=en spellfile=my.utf-8.add",
}
# nvim measures the name with the same unrelated pointers here: it takes "en_us" from the buffer
# (E751 on the .spl file) or an empty name. rvim uses the language of the window.
NVIM_GARBLED = {
    "own block, buffer has a region": "setl spelllang=en_us\nownsyntax vim\nsetl spell spelllang=en_gb",
    "own block, buffer has no language": "setl spelllang=\nownsyntax vim\nsetl spell spelllang=en_us",
}
SCRIPT = """
call setline(1, 'qqqword two')
{setup}
silent! normal! zg
let words = map(glob('**/*.add', 0, 1), 'fnamemodify(v:val, ":t") . ":" . join(readfile(v:val), ",")')
call writefile([fnamemodify(&l:spellfile, ':t'), v:errmsg, string(words), string(spellbadword('qqqword'))], 'out')
qa!
"""


# The commands on a word list and the readers of :mkspell: messages and files.
FILES = r"""
let out = []
func Say(command)
  let v:errmsg = ''
  redir => text
  silent! exe a:command
  redir END
  let g:out += [a:command, v:errmsg] + split(text, "\n")
endfunc
func Load(name)
  exe 'setl spelllang=' .. a:name
endfunc
func Bad(words)
  let g:out += [string(map(a:words, 'spellbadword(v:val)'))]
endfunc
func Ask()
  return [['world', 5], ['help', 7], 'bad', ['third', 'x'], []]
endfunc
let files = []
let e = nr2char(233)
call mkdir('spell')
exe 'set rtp^=' .. getcwd()
setl spell spelllang=en
call setline(1, 'qqqword qqqother')
{setup}
for file in files
  let out += [file] + (filereadable(file) ? readfile(file, 'b') : ['none'])
endfor
" The name of the internal word list is another one in each run.
call map(out, 'substitute(v:val, "\\v(added to|removed from) /.*", "\\1 TEMP", "")')
call writefile(map(out, 'substitute(v:val, "\\V" .. escape(getcwd(), "\\"), "CWD", "g")'), 'out')
qa!
"""
LIST = "setl spellfile=a.utf-8.add\nlet files = ['a.utf-8.add']\n"


def word_file(lines: str) -> str:
    return (f"call writefile({lines}, 'w', 'b')\ncall Say('mkspell! spell/w.utf-8.spl w')\ncall Load('w')\n"
            "call Bad(['caf' .. e, 'plain', 'late'])")


WORDS = {
    "add, mark, undo": LIST + "\n".join(f"call Say('{command}')" for command in (
        "spellgood qqqword", "spellgood qqqother", "spellwrong qqqword", "spellrare qqqrare",
        "spellundo qqqother", "spellundo missing", "2spellgood qqqword", "spellgood! inside",
        "spellundo! inside", "spellwrong qqqrare")),
    "word is there twice": LIST + "call writefile(['qqq', 'qqqx', 'qqq/=', 'qqq'], 'a.utf-8.add')\n"
                           "call Say('spellundo qqq')",
    "last line has no newline": LIST + "call writefile(['one', 'qqq'], 'a.utf-8.add', 'b')\n"
                                "call Say('spellundo qqq')",
    "no directory": "setl spellfile=no/such/a.utf-8.add\ncall Say('spellgood qqq')",
    "loaded and changed": LIST + "silent spellgood one\nnew a.utf-8.add\ncall setline(1, 'changed')\n"
                          "wincmd p\ncall Say('spellgood two')",
    "loaded": LIST + "silent spellgood one\nnew a.utf-8.add\nwincmd p\ncall Say('spellgood two')\n"
              "let out += getbufline('a.utf-8.add', 1, '$')",
    "file in latin1": word_file("0z2F656E636F64696E673D6C6174696E310A636166E90A706C61696E0A"),
    "file in utf-8": word_file("['/encoding=utf-8', 'plain', 'caf' .. e, '']"),
    "encoding is unknown": word_file("['/encoding=nosuch', 'plain', '']"),
    "encoding comes late": word_file("['plain', '/encoding=latin1', 'late', '']"),
    "encoding comes twice": word_file("['/encoding=latin1', '/encoding=latin1', 'plain', '']"),
    "regions": word_file("['/regions=usca', 'plain/1', '']"),
    "affix file in latin1": "call writefile(0z5345542049534F383835392D310A5346582041205920310A"
                            "5346582041203020E973202E0A, 'x.aff')\n"
                            "call writefile(0z320A636166E92F410A706C61696E0A, 'x.dic')\n"
                            "call Say('mkspell! spell/x.utf-8.spl x')\ncall Load('x')\n"
                            "call Bad(['caf' .. e, 'caf' .. e .. e .. 's', 'plain', 'nope'])",
    "suggestions": "call writefile(['hello', 'help', 'world'], 'w')\nsilent mkspell! spell/w.utf-8.spl w\n"
                   "call Load('w')\nset spellsuggest=expr:Ask(),best\n"
                   "call setline(1, 'hello helo wrld helo')\nlet out += spellsuggest('helo')\n"
                   "silent normal! gg0w1z=\nlet out += [getline(1)]\ncall Say('spellrepall')\n"
                   "let out += [getline(1)]\nsilent normal! gg0wve1z=\n"
                   "let out += [getline(1), mode(), string(getpos('.'))]",
}


def run(binary: Path, setup: str, script: str = SCRIPT) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        (Path(tmp) / "s.vim").write_text(script.replace("{setup}", setup))
        env = dict(os.environ, VIMRUNTIME=str(RUNTIME), XDG_STATE_HOME=tmp, XDG_DATA_HOME=tmp, XDG_CONFIG_HOME=tmp)
        try:
            subprocess.run([str(binary), "--clean", "--headless", "-S", "s.vim"], env=env, cwd=tmp,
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
    checks = [(name, run(rvi, setup), run(ORACLE, setup)) for name, setup in CASES.items()]
    checks += [(name, run(rvi, setup, FILES), run(ORACLE, setup, FILES)) for name, setup in WORDS.items()]
    if rvi != ORACLE.resolve():
        want = ["en.utf-8.add", "", "['en.utf-8.add:qqqword']", "['', '']"]
        checks += [(name, run(rvi, setup), want) for name, setup in NVIM_GARBLED.items()]
    fails = [f"FAIL {name}: rvi={got} want={want}" for name, got, want in checks if got != want]
    print("\n".join([*fails, f"spell_ownsyntax_wordlist_parity: {len(checks) - len(fails)}/{len(checks)} pass"]))
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
