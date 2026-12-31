#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for the values of `env` of a job (#771).

nvim makes the environment of a job in a pty in the child, after the fork: a value that is no text is empty there and
the caller hears nothing. A job with pipes has it made in the editor, which gives the error and starts no job.

usage: job_env_values_parity.py <binary>
"""

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

SCRIPT = r"""
let g:out = []
function! Job(pty, value) abort
  let v:errmsg = ''
  let text = []
  let options = {'pty': a:pty, 'env': {'A': a:value, 'B': 'b'}, 'on_stdout': {_, data, __ -> extend(text, data)}}
  try
    let id = jobstart(['/bin/sh', '-c', 'echo "[$A][$B][${A+set}]"'], options)
    let error = v:errmsg
    call add(g:out, [a:pty, string(a:value)[:20], id > 0, error, id > 0 ? jobwait([id], 5000) : [], join(text, '')])
  catch
    call add(g:out, [a:pty, string(a:value)[:20], v:exception, jobwait([0], 0)])
  endtry
endfunction
function! Quiet(pty, value)
  let v:errmsg = ''
  let text = []
  silent! let id = jobstart(['/bin/sh', '-c', 'echo "[$A]"'], {'pty': a:pty, 'env': {'A': a:value}, 'on_stdout': {_, data, __ -> extend(text, data)}})
  call add(g:out, [a:pty, string(a:value)[:20], v:errmsg, id > 0, jobwait([id], 5000), join(text, '')])
endfunction
for s:pty in [v:true, v:false]
  for s:value in ['text', '', 12, -3, 1.5, v:true, v:null, [], [1], {}, {'a': 1}, 0z00, 0z6162, function('tr'), function('tr', ['a']), "a\nb"]
    call Job(s:pty, s:value)
    call Quiet(s:pty, s:value)
  endfor
endfor
call writefile(map(g:out, 'string(v:val)') + ['done'], $OUT)
qa!
"""


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as directory:
        script, out = Path(directory, "t.vim"), Path(directory, "out")
        script.write_text(SCRIPT)
        subprocess.run(
            [binary, "--headless", "-n", "-i", "NONE", "--clean", "-S", str(script)],
            env=editor_env(binary, directory, OUT=str(out)), cwd=directory, stdin=subprocess.DEVNULL, capture_output=True, timeout=90,
        )
        return out.read_text(errors="replace").splitlines() if out.exists() else []


def main() -> int:
    ours, nvim = run(Path(sys.argv[1]).resolve()), run(Path(pinned_nvim()))
    if nvim[-1:] != ["done"]:
        sys.exit("FAIL: no answer of nvim")
    for a, b in zip(ours, nvim):
        if a != b:
            print(f"rvim: {a}\nnvim: {b}")
    print(f"PASS: {len(nvim) - 1} jobs" if ours == nvim else "FAIL")
    return ours != nvim


if __name__ == "__main__":
    sys.exit(main())
