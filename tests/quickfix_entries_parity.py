#!/usr/bin/env python3
"""The entries of a quickfix and a location list are the ones of Neovim 0.12.6: how they are added, selected, counted,
copied to the window of a split, shown and moved with the lines of their buffer.

Usage: quickfix_entries_parity.py [rvim]
"""
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
NVIM = Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"
SCRIPT = r"""
let g:clipboard = {'name': 'fake', 'copy': {'+': {l, t -> 0}, '*': {l, t -> 0}}, 'paste': {'+': {-> []}, '*': {-> []}}}
set noswapfile hidden shortmess+=I
let s:items = [
  \ {'filename': 'a.txt', 'lnum': 2, 'end_lnum': 3, 'col': 4, 'end_col': 5, 'text': "  one\n\t two", 'type': 'E', 'nr': 7},
  \ {'text': 'no file'}, {'filename': 'a.txt', 'lnum': 5, 'text': '', 'type': 'w', 'user_data': {'k': [1, 2]}},
  \ {'filename': './a.txt', 'pattern': 'word 7', 'text': "\t tabs", 'module': 'mod', 'nr': 1234},
  \ {'filename': 'sub/b.txt', 'lnum': 3, 'col': 2, 'vcol': 1, 'text': 'b', 'type': "\x01"},
  \ {'filename': 'sub/b.txt', 'lnum': 3, 'text': 'again', 'valid': 0}, {'bufnr': 999, 'lnum': 1, 'text': 'gone'},
  \ {'filename': 'a.txt', 'lnum': 9, 'module': '', 'pattern': '', 'text': 12, 'user_data': 0},
  \ {'filename': 'sub/b.txt', 'lnum': 8, 'end_lnum': 8, 'col': 1, 'end_col': 1, 'text': 'last', 'type': 'é'}]
func State()
  let lists = []
  for nr in range(1, getqflist({'nr': '$'}).nr)
    let list = getqflist({'nr': nr, 'all': 0})
    let items = map(copy(list.items), {_, e -> extend(copy(e), {'bufnr': bufname(e.bufnr)})})
    let texts = map(split(execute(nr == getqflist({'nr': 0}).nr ? 'clist!' : ''), "\n"), {_, l -> l})
    call add(lists, [items, list.idx, list.size, list.title, list.context, list.changedtick, texts])
  endfor
  let window = map(getwininfo(), {_, w -> [w.quickfix, w.loclist, getbufline(w.bufnr, 1, '$'), line('.', w.winid)]})
  return [lists, window, bufname(), getpos('.'), winnr('$')]
endfunc
let s:out = []
for s:case in json_decode(join(readfile('cases.json'), ''))
  silent! %bwipeout!
  silent! only!
  call setqflist([], 'f')
  edit a.txt
  let v:errmsg = ''
  let s:said = []
  for s:line in s:case
    try
      call add(s:said, execute(s:line))
    catch
      call add(s:said, v:exception)
    endtry
  endfor
  call add(s:out, [s:said, State(), v:errmsg])
endfor
call writefile([json_encode(s:out)], 'out.json')
qall!
"""
SET = "call setqflist(s:items)"
ERRORS = "let &efm = '%EError %n: %m,%Cfile %f,%Cline %l,%Cmore %m,%Z%p^,%DEnter %f,%XLeave,%-Gskip%.%#,%f:%l:%c:%m,%f:%l:%m,%P>%f,%Q<,%l: %m'"
TEXT = ["Error 3: first", "more of it", "more", "file a.txt", "line 4", "  ^", "skip this", "Enter sub", "b.txt:2:two",
        "Leave", "b.txt:3:three", "nothing", ">a.txt", "6: in it", "<", "7: out", "Error 5: open", "more text"]
SELECT = ["cnext", "cnext 3", "3cnext", "cprevious", "cc", "cc 4", "cc 99", "clast", "cfirst", "cfirst 3", "cnfile", "cpfile",
          "2cc", "cabove", "cbelow", "2cbelow", "cbefore", "cafter", "cafter 2", "clist", "clist 2, 4", "clist -2,", "clist +2",
          "filter /one/ clist", "filter! /a.txt/ clist", "filter /mod/ clist", "99cnext", "cprevious 99"]
CASES = [[SET], [SET, "copen"], [SET, "copen", "call setqflist(s:items, 'a')"], [SET, "copen", "call setqflist(s:items[2:4], 'r')"],
         *[[SET, command] for command in SELECT], *[[SET, "cc 4", command, command] for command in SELECT],
         *[[SET, "cc 4", f"call setqflist(s:items[{start}:], '{action}')"] for start in (0, 2, 4, 9) for action in " aru"],
         *[[SET, f"call setqflist([], 'a', {{'idx': {n}}})", "cc"] for n in (-1, 0, 1, 2, 5, 9, 10, "'$'", "'x'")],
         *[[SET, f"echo getqflist({{'idx': {n}, 'items': 0, 'size': 0}})"] for n in (-1, 0, 1, 2, 5, 9, 10)],
         [SET, "call setqflist([{'text': 'x'}, {'text': 'y'}])", "cnext", "cc 2"], ["cnext", "cc", "clist", "copen"],
         *[[SET, "cc 3", "let &l:lazyredraw = 0", change, "cc", "clist"] for change in
           ("1,2delete", "5delete", "call append(0, ['x', 'y', 'z'])", "3,9move 0", "%delete")],
         [ERRORS, f"cexpr {TEXT!r}"], [ERRORS, f"cexpr {TEXT!r}", "copen", f"caddexpr {TEXT[:9]!r}"],
         [ERRORS, "cexpr ['more of nothing', 'line 4']"], [ERRORS, "cexpr ['Enter ', 'b.txt:1:x']"],
         [ERRORS, f"echo getqflist({{'lines': {TEXT!r}}})"], [SET, "cdo let g:x = 1", "echo g:x"], [SET, "cfdo normal! x"],
         ["call setqflist([], ' ', {'items': s:items, 'context': {'c': [1]}, 'title': 'T'})", "copen", "echo w:quickfix_title"],
         [SET, "set quickfixtextfunc={d->map(range(d.start_idx,d.end_idx),'v:val%3==0?\"\":\"L\"..v:val')}", "copen",
          "call setqflist(s:items, 'a')", "set quickfixtextfunc="],
         [SET, "vimgrep /word/g a.txt sub/b.txt", "cnfile"], ["vimgrep /wrd/f a.txt", "clist"], [SET, "cd sub", "copen", "cd .."]]
# Another window gets a copy of a location list.
SPLITS = [[SET, *steps] for steps in (["split"], ["cc 4", "vsplit", "cnext"], ["cc 5", "tab split", "call setqflist([], 'r')"],
                                      ["call setqflist([], 'a', {'context': {'c': [1]}, 'title': 'T'})", "split", "copen"],
                                      ["call setqflist([{'text': 'none is valid'}, {'text': 'x'}])", "split", "cc"],
                                      ["call setqflist(s:items[3:])", "colder", "split", "cnewer"], ["copen", "split", "2cc"])]


def location(text: str) -> str:
    """The same for the location list of the current window."""
    text = text.replace("setqflist(", "setloclist(0, ").replace("getqflist(", "getloclist(0, ").replace("vimgrep", "lvimgrep")
    text = re.sub(r"(^|(?<=/ )|\b\d+)c(?=(expr|addexpr|next|previous|last|first|nfile|pfile|above|below|before|after|list|do|"
                  r"fdo|open|older|newer)\b)", r"\1l", text)
    return re.sub(r"^(\d*)cc\b", r"\1ll", text)


def run(binary: Path, script: str, cases: list) -> list:
    with tempfile.TemporaryDirectory(prefix="qf-entries-") as scratch:
        work = Path(scratch, "work")
        (work / "sub").mkdir(parents=True)
        for name in ("a.txt", "sub/b.txt"):
            (work / name).write_text("".join(f"{name[-5]} word {n}\n" for n in range(1, 11)))
        (work / "case.vim").write_text(script)
        (work / "cases.json").write_text(json.dumps(cases))
        done = subprocess.run([binary, "--clean", "--headless", "-n", "-i", "NONE", "-S", "case.vim"], cwd=work,
                              env=editor_env(binary, scratch, NVIM_LOG_FILE=f"{scratch}/log"), stdin=subprocess.DEVNULL, capture_output=True,
                              timeout=240, check=False)
        out = work / "out.json"
        return json.loads(out.read_text().replace(str(work.resolve()), "WORK")) if out.is_file() else [f"ended with {done.returncode}: {done.stderr[-300:]}"]


def main() -> int:
    rvi = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    for binary in (rvi, NVIM):
        if not binary.is_file():
            print(f"quickfix_entries_parity: missing binary {binary}")
            return 1
    bad = count = 0
    for turn in (str, location):
        cases = [[turn(line) for line in case] for case in CASES + (SPLITS if turn is location else [])]
        want, got = (run(binary, turn(SCRIPT), cases) for binary in (NVIM, rvi))
        count += len(cases)
        if len(want) != len(cases) or len(got) != len(cases):
            print(f"nvim {want[-1:]!s:.400}\nrvim {got[-1:]!s:.400}")
            return 1
        for case, a, b in zip(cases, want, got, strict=True):
            if a != b:
                bad += 1
                a, b = json.dumps(a), json.dumps(b)
                at = max(0, next(i for i, (x, y) in enumerate(zip(a + "\n", b + "\r", strict=False)) if x != y) - 100)
                print(f"{case}\n  nvim {a[at:at + 300]}\n  rvim {b[at:at + 300]}")
    print(f"quickfix_entries_parity: {count - bad}/{count} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
