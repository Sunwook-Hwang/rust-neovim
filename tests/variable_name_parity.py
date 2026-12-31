#!/usr/bin/env python3
"""Which variable a name leads to, against nvim 0.12.6: with a scope, without one, and `version`.

`version` is the only `v:` variable that scripts reach without the `v:`. Each command runs on the top
level and in a function, where a name without a scope is local; the message of a command that fails
is part of the result.
usage: variable_name_parity.py [binary]
"""

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
NAMES = ["version", "versio", "versions", "Version", "count", "errmsg", "shell_error", "this_session", "x", "nope", "a#b"]
NAMES += [f"{scope}:{name}" for scope in "gslabwtvq" for name in ("version", "x", "nope", "a:b", "")]
NAMES += ["", ":", ":x", "1", "firstline", "a:000", "a:0", "a:1", "a:firstline", "v:count", "v:errmsg", "v:true"]
# `{}` is the name; each result is reported with the message, if any.
COMMANDS = [
    "let r = {}",
    "let r = {} + 1",
    "let r = exists('{}')",
    "let r = get(g:, '{}', 'none')",
    "let {} = 5 | let r = {}",
    "let {} += 1 | let r = {}",
    "let {} .= 'a' | let r = {}",
    "let {}.y = 1",
    "let {}[0] = 1",
    "const {} = 7 | let r = {}",
    "lockvar {} | let r = islocked('{}')",
    "unlockvar {} | let r = islocked('{}')",
    "unlet {}",
    "unlet! {}",
    "for {} in [1, 2] | endfor | let r = {}",
    "let r = map([1], {{-> {}}})",
    "let r = execute('let {}')",
]
# A locked scope would stop the script itself, and what a whole scope holds differs between two runs.
WHOLE_SCOPE = ("lockvar", "let r = map", "let r = execute")
CASES = [
    command.replace("{}", name).replace("{{", "{").replace("}}", "}")
    for name in NAMES
    for command in COMMANDS
    if not (name == "" or name.endswith(":")) or not command.startswith(WHOLE_SCOPE)
]
SCRIPT = """
func Try(command)
  let l:r = ''
  try
    execute a:command
  catch
    return v:exception
  endtry
  return l:r
endfunc
" The dictionary of a scope holds what differs between two runs.
func Shown(value)
  return type(a:value) == v:t_dict ? 'a Dictionary' : string(a:value)
endfunc
func Fresh()
  silent! unlockvar g:x s:x b:x w:x t:x
  unlet! g:x g:version g:r g:versio g:versions g:Version s:x s:version
  let v:errmsg = ''
  let g:x = 1
  let s:x = 2
  let b:x = 3
  let w:x = 4
  let t:x = 5
endfunc
func Local(command, ...) range
  let x = 8
  let l:r = ''
  try
    execute a:command
  catch
    return v:exception
  endtry
  return l:r
endfunc
let s:out = []
for s:command in readfile($CASES)
  for s:place in ['top', 'local']
    silent! call Fresh()
    let g:r = ''
    if s:place ==# 'local'
      let s:got = Local(s:command, 'extra')
    else
      try
        execute s:command
        let s:got = g:r
      catch
        let s:got = v:exception
      endtry
    endif
    call add(s:out, s:place . ' ' . s:command . ' => ' . Shown(s:got) . ' ' . string(v:version))
  endfor
endfor
call writefile(s:out, $RESULT)
qall!
"""


def results(binary: Path, home: Path) -> list[str]:
    home.mkdir()
    (home / "cases").write_text("\n".join(CASES))
    (home / "run.vim").write_text(SCRIPT)
    env = editor_env(binary, str(home)) | {"CASES": str(home / "cases"), "RESULT": str(home / "result")}
    argv = [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(home / "run.vim")]
    done = subprocess.run(argv, env=env, capture_output=True, text=True, timeout=120)
    result = home / "result"
    if not result.exists():
        raise SystemExit(f"FAIL: {binary} wrote no result (exit {done.returncode}): {done.stderr[-2000:]}")
    return result.read_text().splitlines()


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    with tempfile.TemporaryDirectory(prefix="variable-name-") as home:
        want, got = (results(b, Path(home) / n) for n, b in (("nvim", ORACLE), ("rvim", binary)))
    different = [(w, g) for w, g in zip(want, got) if w != g]
    for w, g in different[:20]:
        print(f"nvim: {w}\nrvim: {g}")
    failed = bool(different) or not len(want) == len(got) == 2 * len(CASES)
    print(f"FAIL ({len(different)} of {len(want)}, {len(got)} results)" if failed else f"PASS ({len(want)} results)")
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())
