#!/usr/bin/env python3
"""Every boolean option set to any number by each way to set it reads like in nvim 0.12.6 (#768).

`:let &modified=-1` left -1 in the global value: it took the stored number and not the value that a read gives.
After each `:let`, setbufvar(), setwinvar(), settabvar(), settabwinvar() and nvim_set_option_value() the values of both
scopes and what `:set`, `:setglobal` and `:setlocal` show are compared.

usage: option_boolean_scopes_parity.py <binary>
"""

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
SCRIPT = r"""
let s:out = []
let s:options = luaeval("vim.tbl_filter(function(n) return vim.api.nvim_get_option_info2(n,{}).type == 'boolean' end, vim.tbl_keys(vim.api.nvim_get_all_options_info()))")
let s:ways = ['let &%s=%d', 'let &g:%s=%d', 'let &l:%s=%d', 'call setbufvar("","&%s",%d)', 'call setwinvar(0,"&%s",%d)', 'call settabvar(1,"&%s",%d)',
      \ 'call settabwinvar(1,1,"&%s",%d)', 'lua vim.api.nvim_set_option_value("%s",%d,{})', 'let &%s+=%d']
func s:Show(name, way)
  let shown = map(['&', '&g:', '&l:'], {_, scope -> eval(scope .. a:name)})
  let shown += map(['set ', 'setglobal ', 'setlocal '], {_, command -> execute(command .. a:name .. '?')[1:]})
  call add(s:out, a:way .. ' ' .. string(shown))
endfunc
for s:name in sort(s:options)
  if s:name ==# 'paste' | continue | endif
  for s:number in [-1, -7, 0, 2, -1, 0]
    for s:way in s:ways
      let s:command = printf(s:way, s:name, s:number)
      try | exe 'silent ' .. s:command | catch | call add(s:out, s:command .. ' ' .. v:exception) | endtry
      call s:Show(s:name, s:command)
    endfor
  endfor
  exe 'silent! set ' .. s:name .. '&'
endfor
call writefile(s:out, $OPTION_OUT)
qa!
"""


def answers(binary: Path, home: str) -> list[str]:
    script, result = Path(home, "options.vim"), Path(home, "result")
    script.write_text(SCRIPT)
    result.unlink(missing_ok=True)
    environment = editor_env(binary, home)
    environment["OPTION_OUT"] = str(result)
    command = [str(binary), "-n", "-i", "NONE", "--clean", "--headless", "-S", str(script)]
    done = subprocess.run(command, env=environment, cwd=home, stdin=subprocess.DEVNULL, capture_output=True, timeout=60)
    lines = result.read_text().splitlines() if result.exists() else []
    return lines + [f"exit code {done.returncode}"]


def main() -> int:
    binary = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory() as scratch:
        home = os.path.realpath(scratch)
        expected, actual = answers(ORACLE, home), answers(binary, home)
    failures = [f"nvim: {want}\n    rvim: {got}" for want, got in zip(expected, actual) if want != got]
    if len(expected) < 5000 or len(expected) != len(actual):
        failures.append(f"{len(expected)} answers in nvim, {len(actual)} in rvim: {expected[-1]}, {actual[-1]}")
    for failure in failures[:20]:
        print(f"[FAIL] {failure}")
    print(f"{len(failures)} differences" if failures else f"PASS ({len(expected)} answers)")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
