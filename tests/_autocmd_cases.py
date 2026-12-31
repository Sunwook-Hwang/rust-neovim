"""Run many small cases in an editor that one of them may end.

The script defines `Case(case)`, which returns what the case saw. Each case runs in an empty directory
of its own, after all buffers and the autocommands of group T are gone. When a case ends the editor or
hangs, that is its result, and a new editor goes on with the next case.

No editor outlives the test: one that loops does not see that its input is closed. Ending the test
ends the editors that run, and the system ends an editor whose test was killed (`CPU_LIMIT`).
"""
# make-test: skip import-only helper exercised by the parity tests

from __future__ import annotations

import json
import signal
import subprocess
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from pathlib import Path
from queue import Empty

from _editor_env import editor_env
from embed_input_flush_parity import EmbedSession

# Seconds for one case.
LIMIT = 30
# Seconds of processor time for one editor, which takes many cases.
CPU_LIMIT = 300
# The editors that run now.
RUNNING: set[subprocess.Popen] = set()
DRIVER = r"""
set columns=400 nomore noswapfile nofsync hidden shortmess-=F
augroup T
augroup END
func! Reset() abort
  autocmd! T
  silent! tabonly!
  silent! only!
  silent! %bwipeout!
  silent! %argdelete
  let v:errmsg = ''
endfunc
let s:base = '@DIR@'
let s:cases = json_decode(readfile(s:base .. '/cases'))
let s:next = @FIRST@
for s:at in range(@FIRST@, len(s:cases) - 1)
  if s:next != s:at
    break
  endif
  call Reset()
  call mkdir(s:base .. '/w/' .. s:at, 'p')
  exe 'cd' s:base .. '/w/' .. s:at
  let s:seen = Case(s:cases[s:at])
  let s:seen = substitute(string(s:seen), '\V' .. s:base .. '/w/' .. s:at .. '\>', '<D>', 'g')
  " A quickfix buffer lives on in the next cases, with the name that one of them gave it.
  let s:seen = substitute(s:seen, '\V' .. s:base, '<B>', 'g')
  try
    let s:line = json_encode([s:at, s:seen])
  catch /E474:/
    " A message cut inside a character is no UTF-8.
    let s:line = json_encode([s:at, strtrans(s:seen)])
  endtry
  call writefile([s:line], s:base .. '/out', 'a')
  let s:next += 1
endfor
call writefile(['"end"'], s:base .. '/out', 'a')
qall!
"""


def _command(*command: str) -> list[str]:
    return ["/bin/sh", "-c", f'ulimit -t {CPU_LIMIT} && exec "$0" "$@"', *command]


@contextmanager
def _ending_editors():
    """SIGTERM and SIGINT end the editors that run, then the test."""
    if threading.current_thread() is not threading.main_thread():
        yield
        return

    def end(number: int, _frame: object) -> None:
        # The threads start no other editor once the first line has run.
        STOPPED.set()
        for editor in list(RUNNING):
            editor.kill()
        sys.exit(128 + number)

    before = {number: signal.signal(number, end) for number in (signal.SIGTERM, signal.SIGINT)}
    try:
        yield
    finally:
        for number, handler in before.items():
            signal.signal(number, handler)


STOPPED = threading.Event()


def _slice(binary: str | Path, script: str, cases: list) -> list[str]:
    results: list[str] = []
    with tempfile.TemporaryDirectory() as made:
        home = Path(made).resolve()
        out = home / "out"
        (home / "cases").write_text(json.dumps(cases))
        while len(results) < len(cases) and not STOPPED.is_set():
            out.write_text("")
            driver = DRIVER.replace("@DIR@", str(home)).replace("@FIRST@", str(len(results)))
            (home / "x.vim").write_text(script + driver)
            with (home / "log").open("wb") as log:
                editor = subprocess.Popen(
                    _command(str(binary), "--headless", "-u", "NONE", "-i", "NONE", "-S", str(home / "x.vim"), "-c", "cquit"),
                    cwd=home, env=editor_env(binary, home / "home"), stdin=subprocess.DEVNULL, stdout=log, stderr=log)
                RUNNING.add(editor)
                size, since, ended = 0, time.monotonic(), None
                while ended is None:
                    try:
                        ended = f"exit {editor.wait(timeout=0.5)}"
                    except subprocess.TimeoutExpired:
                        if out.stat().st_size != size:
                            size, since = out.stat().st_size, time.monotonic()
                        elif time.monotonic() - since > LIMIT:
                            editor.kill()
                            editor.wait()
                            ended = "hang"
                RUNNING.discard(editor)
            seen = [json.loads(line) for line in out.read_text(errors="replace").splitlines()]
            whole = bool(seen) and seen[-1] == "end"
            results += [text for _, text in (seen[:-1] if whole else seen)]
            if whole and len(seen) == 1:
                # An error in `Case` itself leaves no line. When another case ran before it in this editor, a new
                # one repeats it: nvim can be broken by what an earlier case did.
                results.append("NO RESULT")
            if not whole:
                results.append(f"ENDED: {ended}")
    return results


# One case in an editor that has started, over the API.
ONE = r"""
func! One(base, at, case) abort
  call Reset()
  let dir = a:base .. '/w/' .. a:at
  call mkdir(dir, 'p')
  exe 'cd' dir
  let seen = substitute(string(Case(a:case)), '\V' .. dir .. '\>', '<D>', 'g')
  " On macOS a name can have the resolved directory in it.
  return strtrans(substitute(seen, '\V\(/private\)\?' .. a:base, '<B>', 'g'))
endfunc
"""


def _slice_ui(binary: str | Path, script: str, cases: list) -> list[str]:
    results: list[str] = []
    with tempfile.TemporaryDirectory() as made:
        home = Path(made).resolve()
        (home / "x.vim").write_text(DRIVER[: DRIVER.index("let s:base")].replace("columns=400 ", "") + script + ONE)
        command = _command(str(binary), "--headless", "-u", "NONE", "-i", "NONE", "--embed")
        while len(results) < len(cases) and not STOPPED.is_set():
            editor = EmbedSession(command, editor_env(binary, home / "home"))
            RUNNING.add(editor.proc)
            try:
                editor.attach_ui(60, 20, {"rgb": True, "ext_linegrid": True})
                editor.request("nvim_command", [f"source {home}/x.vim"])
                while len(results) < len(cases) and not STOPPED.is_set():
                    at = len(results)
                    try:
                        results.append(editor.request("nvim_call_function", ["One", [str(home), at, cases[at]]], LIMIT))
                    except RuntimeError as error:
                        results.append(str(error))
            except (OSError, Empty) as error:
                results.append("ENDED: hang" if isinstance(error, Empty) else "ENDED: exit")
            finally:
                editor.close()
                RUNNING.discard(editor.proc)
    return results


def run_cases(binary: str | Path, script: str, cases: list, jobs: int = 4, *, ui: bool = False) -> list[str]:
    """What `Case` returned for each case, or `ENDED: ...` when the editor did not live through it.

    The cases run while the editor starts, where no OptionSet event comes, or with `ui` in a started
    editor that has a screen to draw."""
    run = _slice_ui if ui else _slice
    step = max(1, -(-len(cases) // jobs))
    parts = [cases[at : at + step] for at in range(0, len(cases), step)]
    with _ending_editors(), ThreadPoolExecutor(jobs) as pool:
        return [text for part in pool.map(lambda part: run(binary, script, part), parts) for text in part]
