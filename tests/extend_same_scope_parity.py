#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for extend() of a dictionary with itself (#708).

Nothing changes, but a scope refuses a name that is no variable name, and "error" refuses the first name.

usage: extend_same_scope_parity.py <binary>
"""

from pathlib import Path
import subprocess
import sys

from _editor_env import editor_env, oracle_path, same_directory

SCRIPT = r"""
let s:out = []
func s:try(what)
  try
    call add(s:out, a:what .. ' -> ' .. string(len(eval(a:what))))
  catch
    call add(s:out, a:what .. ' -> ' .. v:exception)
  endtry
endfunc
let d = {'a-b': 1}
let e = {}
for s:round in range(2)
  for s:scope in ['g:', 'b:', 'w:', 't:', 'd', 'e']
    for s:action in ['', ', "keep"', ', "force"', ', "error"']
      call s:try('extend(' .. s:scope .. ', ' .. s:scope .. s:action .. ')')
    endfor
  endfor
  " Without a bad name first, then with one.
  lua for _, scope in ipairs({ 'g', 'b', 'w', 't' }) do vim[scope]['a-b'] = 1 end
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
    assert any("E461" in line for line in want), want
    wrong = [f"nvim {a}\nrvim {b}" for a, b in zip(want, got, strict=True) if a != b]
    if wrong:
        raise SystemExit("\n".join(wrong) + f"\nFAIL: {len(wrong)} of {len(want)} differ")
    print(f"PASS: extend() of a dictionary with itself ({len(want)} answers)")


if __name__ == "__main__":
    main()
