#!/usr/bin/env python3
"""Mark motions and :marks / :delmarks match nvim, errors included.

Generated matrix: every kind of mark motion (' ` g' g` g; g, CTRL-O Tab ]' [` ...) over set, unset,
invalid and other-file marks, alone, with a count and after an operator; and both commands over
good, empty and rejected arguments.

Usage: mark_motion_command_parity.py [rvi-binary]
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
MARKS = ["a", "b", "z", "A", "B", "0", "'", "`", '"', "[", "]", "<", ">", "^", ".", "(", ")", "{", "}", "?", "-", "1"]
MOTIONS = [f"{key}{mark}" for key in ("'", "`", "g'", "g`") for mark in MARKS]
MOTIONS += [f"{n}{key}" for n in ("", "2", "9") for key in ("g;", "g,", "<C-o>", "<Tab>", "]'", "]`", "['", "[`")]
KEYS = MOTIONS + [f"d{m}" for m in MOTIONS] + [f"3{m}" for m in ("'a", "`a", "'z", "`A")]
KEYS += [f"ma{m}{m}" for m in ("''", "``", "<C-o>", "g;")] + ["vj'a", "v`b", "vjj]'", "y`b", "c`bX<Esc>", "'A''", "`B``"]
COMMANDS = ["marks", "marks a", "marks abA", "marks z", "marks '", "marks aB\"", "marks ]", "marks é", "marks |echo 1",
            "delmarks a", "delmarks a-b", "delmarks b-a", "delmarks a-", "delmarks a-B", "delmarks A 0", "delmarks",
            "delmarks!", "delmarks! a", "delmarks ?", "delmarks a,b", "delmarks é", "delmarks \\\"^.[]", "delmarks <>",
            "delmarks -", "delmarks a b x", "delmarks :", "delm! | marks", "keepjumps normal! 'a"]
# :lockmarks keeps '[ and '] through every operator (it was tested as :browse, bit 0x40).
OPERATORS = ["dd", "x", "dw", "2dd", "D", ">>", "==", "J", "gJ", "g~~", "gUw", "g??", "~", "rx", "yy", "p", "P", "yyp",
             "vj~", "vjrx", "vjJ", "vjp", "vj>", "gqq", "gww", ".", "u", "&"]
COMMANDS += [f"{modifier} normal! {keys}" for modifier in ("lockmarks", "browse", "keepmarks") for keys in OPERATORS]

SCRIPT = r"""
let s:out = []
func s:Setup()
  silent! only!
  silent! %bwipe!
  delmarks!
  delmarks A-Z0-9
  edit! b.txt
  call cursor(2, 3)
  normal! mB
  edit! a.txt
  clearjumps
  call cursor(6, 4)
  normal! mb
  call cursor(3, 2)
  normal! ma
  call cursor(5, 5)
  normal! mA
  call cursor(8, 1)
  exe "normal! ix\<Esc>"
  call cursor(4, 2)
  exe "normal! iy\<Esc>"
  exe "normal! 2GVj\<Esc>"
  normal! 7G
  let v:errmsg = ''
endfunc
func s:State()
  return string([fnamemodify(bufname(), ':t'), getcurpos()[1:4], mode(1), v:errmsg, getline(1, '$'),
        \ map(getmarklist('%'), {_, m -> [m.mark, m.pos[1:]]}), map(getmarklist(), {_, m -> [m.mark, m.pos[1:]]}),
        \ getjumplist()[1], map(copy(getjumplist()[0]), {_, j -> [j.lnum, j.col]}), getchangelist()[1]])
endfunc
for s:case in readfile('keys')
  call s:Setup()
  try
    call feedkeys(nvim_replace_termcodes(s:case, v:true, v:true, v:true), 'tx')
  catch
    call add(s:out, s:case . ' ! ' . v:exception)
  endtry
  call add(s:out, s:case . ' => ' . s:State())
endfor
for s:case in readfile('commands')
  call s:Setup()
  let s:text = ''
  try
    let s:text = execute(s:case)
  catch
    call add(s:out, s:case . ' ! ' . v:exception)
  endtry
  call extend(s:out, [s:case . ' => ' . s:State()] + split(s:text, "\n"))
endfor
call writefile(s:out + ['END'], 'out')
qa!
"""


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as directory:
        tmp = Path(directory).resolve()
        (tmp / "a.txt").write_text("".join(f"line {n} of the text\n" for n in range(1, 10)))
        (tmp / "b.txt").write_text("one\ntwo words\nthree\n")
        (tmp / "keys").write_text("\n".join(KEYS) + "\n")
        (tmp / "commands").write_text("\n".join(COMMANDS) + "\n")
        (tmp / "s.vim").write_text(SCRIPT)
        done = subprocess.run(
            [str(binary), "--clean", "-n", "-i", "NONE", "--headless", "-S", "s.vim"],
            env=editor_env(binary, tmp / "home"), cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, timeout=120,
        )
        out = tmp / "out"
        assert out.is_file(), f"{binary}: no result, rc={done.returncode}: {done.stderr[-400:]!r}"
        return out.read_text().splitlines()


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    ours, theirs = run(binary), run(Path(oracle_path()))
    assert theirs[-1] == "END" and len(theirs) > len(KEYS) + len(COMMANDS)
    different = [(a, b) for a, b in zip(ours, theirs) if a != b]
    for a, b in different[:8]:
        print(f"  rvim: {a}\n  nvim: {b}")
    if different or len(ours) != len(theirs):
        print(f"FAIL mark_motion_command_parity: {len(different)} lines differ, {len(ours)} vs {len(theirs)} lines")
        return 1
    print(f"PASS mark_motion_command_parity ({len(KEYS)} key cases, {len(COMMANDS)} commands)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
