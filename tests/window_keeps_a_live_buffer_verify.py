#!/usr/bin/env python3
"""No window shows a buffer that is gone, whatever an autocommand does while the command-line window closes.

Not a comparison: nvim 0.12.6 wipes the buffer of the command-line window also when the window could
not be closed (moved to another tab page, or the last one) and then reads freed memory.
"""
from __future__ import annotations

import argparse
import itertools
import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

EVENTS = ["WinEnter", "BufEnter", "WinLeave", "BufLeave", "BufWinLeave", "CmdwinLeave", "WinClosed"]
# "always": again for each event that the command itself causes
DAMAGE = ["always wincmd T", "wincmd T", "call nvim_win_close(win_getid(1), 1)", "only!", "tabnew", "wincmd p", "new"]
CLOSERS = [":q\\<CR>", "\\<C-c>\\<CR>", ":call nvim_win_hide(0)\\<CR>", ":call win_execute(win_getid(winnr('$')), 'close')\\<CR>"]
SCRIPT = r"""
let g:state = []
function Look()
  let shown = map(getwininfo(), {_, w -> w.bufnr})
  let gone = filter(copy(shown), {_, b -> !bufexists(b)})
  return [len(shown), gone, map(range(1, tabpagenr('$')), {_, t -> tabpagebuflist(t)}) == [] ]
endfunction
@FLOAT@
augroup damage
  au @EVENT@ * @ONCE@ ++nested silent! @DAMAGE@
augroup END
silent! call feedkeys("q:@CLOSER@", 'tx!')
au! damage
let state = [Look()]
" the next buffers take the place of a freed one
for i in range(3) | silent! exe 'badd next' .. i | endfor
call add(state, Look())
tabdo windo let b:seen = bufname('%') .. line('$')
silent! tabonly! | silent! only!
call add(state, Look())
call setline(1, 'text')
call add(state, [getline(1), bufnr('%') > 0, winbufnr(0) == bufnr('%')])
call writefile([json_encode(state)], $OUT)
qa!
"""


def outcome(binary: str, script: str) -> str | None:
    """What is wrong, if anything."""
    with tempfile.TemporaryDirectory(prefix="live-buffer-") as directory:
        (Path(directory) / "script.vim").write_text(script, encoding="utf-8")
        done = subprocess.run(
            [binary, "--clean", "--headless", "-n", "-S", "script.vim", "-c", "cquit 9"],
            cwd=directory, env=editor_env(binary, directory, OUT="out.json"), capture_output=True, text=True,
            timeout=60, stdin=subprocess.DEVNULL, check=False)
        out = Path(directory) / "out.json"
        if done.returncode or not out.exists():
            return f"exit {done.returncode}: {done.stderr[-300:]}"
        *looks, last = json.loads(out.read_text(encoding="utf-8"))
        if any(gone for _, gone, _ in looks) or last != ["text", True, True]:
            return json.dumps([looks, last])
    return None


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda path: str(Path(path).resolve()))
    options = parser.parse_args()
    float_window = "call nvim_open_win(0, 1, #{relative: 'cursor', row: 1, col: 0, width: 20, height: 4})"
    cases = list(itertools.product(EVENTS, DAMAGE, CLOSERS, ["", float_window]))
    # one of the four ways to close a window with each event, damage and float: every pair is there
    cases = [case for i, case in enumerate(cases) if (i // 2 + i // 8 + i // 56) % 4 == 0]
    failures = 0
    for event, damage, closer, float_line in cases:
        script = SCRIPT
        once, command = ("", damage[7:]) if damage.startswith("always ") else ("++once", damage)
        for key, value in (("EVENT", event), ("ONCE", once), ("DAMAGE", command), ("CLOSER", closer), ("FLOAT", float_line)):
            script = script.replace(f"@{key}@", value)
        if wrong := outcome(options.binary, script):
            failures += 1
            print(f"FAIL {event} | {damage} | {closer} | float {bool(float_line)}: {wrong[:300]}")
    print(f"{len(cases) - failures}/{len(cases)} cases keep every window on a live buffer")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
