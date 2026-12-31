#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for `#<N`, the Nth name of v:oldfiles (#763).

A number that is too high says so with E684, a negative one counts from the end.

usage: oldfile_number_parity.py <binary>
"""

from pathlib import Path
import subprocess
import sys

from _editor_env import editor_env, oracle_path, same_directory

SCRIPT = r"""
let s:out = []
let s:commands = ['e #<3', 'w #<7', 'split #<3', 'e #<-1', 'e #<-2', 'e #<-3', 'e #<0', 'e #<1', 'e #<', 'e #<x',
  \ 'argadd #<9', 'silent! e #<3', 'sview #<2', 'let g:name = expand("#<9")', 'let g:name = expand("#<-1")',
  \ 'let g:name = expand("#<2:t")', 'let g:name = expandcmd("#<4 #<1")']
for s:files in [['f1', 'f2'], [], [3, ['x'], '', 'a b', {}]]
  for s:command in s:commands
    let v:oldfiles = s:files
    let [v:errmsg, g:name] = ['', '']
    try
      exe s:command
      let s:said = ''
    catch
      let s:said = v:exception
    endtry
    call add(s:out, printf('%s %s -> %s %s %s %s', s:files, s:command, s:said, bufname(), g:name, v:errmsg))
    silent %argdelete
    silent %bwipe!
  endfor
endfor
call writefile(s:out, 'out')
qall!
"""


def run(binary: Path) -> list[str]:
    with same_directory() as home:
        script = home / "script.vim"
        script.write_text(SCRIPT, encoding="utf-8")
        result = subprocess.run(
            [str(binary), "--clean", "--headless", "-n", "-i", "NONE", "-S", str(script), "-c", "cquit"],
            env=editor_env(binary, home), cwd=home, stdin=subprocess.DEVNULL, capture_output=True, text=True,
            timeout=60,
        )
        if result.returncode or result.stderr:
            raise SystemExit(f"{binary}: exit {result.returncode}\n{result.stderr[-3000:]}")
        return (home / "out").read_text(encoding="utf-8").splitlines()


def main() -> None:
    want, got = run(oracle_path()), run(Path(sys.argv[1]).resolve())
    assert any("E684" in line for line in want), want
    wrong = [f"nvim {a}\nrvim {b}" for a, b in zip(want, got, strict=True) if a != b]
    if wrong:
        raise SystemExit("\n".join(wrong) + f"\nFAIL: {len(wrong)} of {len(want)} differ")
    print(f"PASS: names of v:oldfiles by number ({len(want)} answers)")


if __name__ == "__main__":
    main()
