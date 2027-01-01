#!/usr/bin/env python3
"""The swap file has every change, also when nobody looked at the changed lines again.

A block of text that is changed for the first time gets a page in the swap file. The blocks above it
named it by its old number, which says "these lines are in the original file", until something went to
one of its lines again. So after `:%s` or nvim_buf_set_lines(), an idle moment and a hard end, recovery
gave the old text.

Each operation is done in a new editor, which then ends in one of these ways:
- idle: nothing happens for 'updatetime', then SIGKILL;
- count: 'updatecount' keys are typed, then SIGKILL;
- preserve: `:preserve`, then SIGKILL;
- TERM: SIGTERM.
This editor and nvim then recover the same swap file. The text, 'fileformat' and 'fileencoding' must be
those of an editor that did the same and was not ended: nothing may look at the text of the first one,
which would hide the fault. nvim's own swap files are not looked at, it has the fault for some commands.

Usage: swap_file_hard_end_verify.py [EDITOR [OPERATION...]]
"""
from __future__ import annotations

import os
import queue
import signal
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path
from embed_input_flush_parity import EmbedSession

ROOT = Path(__file__).resolve().parents[1]
BINARY = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
NVIM = oracle_path()
COUNT = 9000
# More than 170 blocks, so that the tree has pointer blocks below its root.
TEXT = "".join(f"line {i} the quick brown \u00e9\ud55c\uae00 fox {'x' * (i % 61)}\n" for i in range(1, COUNT + 1))
ENDS = ("idle", "count", "preserve", "TERM")

CHANGE = "exe '%s/line/LINES/'"
# Each step is an Ex command, or keys after "=".
OPERATIONS: dict[str, list[str]] = {
    "substitute longer": [CHANGE],
    "substitute shorter": ["%s/quick //"],
    "substitute same length": ["%s/line/LINE/"],
    "substitute some lines": ["1,1500s/line/LINES/"],
    "substitute the end": ["8000,$s/$/ end/"],
    "global substitute": ["g/7/s/$/ seven/"],
    "global delete": ["g/3/d _"],
    "global normal": ["g/5 the/normal! Ax"],
    "sort": ["sort! /quick/"],
    "filter": ["%!tr a-z A-Z"],
    "filter some lines": ["100,2000!tr a-z A-Z"],
    "read": ["4000r other.txt"],
    "move": ["5000,$m0"],
    "copy": ["1,3000t$"],
    "delete": ["500,6000d"],
    "delete all": ["%d"],
    "retab": ["%s/ /\\t/g", "set expandtab", "%retab!"],
    "left": ["%>", "%left 2"],
    "format": ["set textwidth=50", "=2000Ggq900j"],
    "indent": ["set shiftwidth=4", "1,3000>", "=1000G=900j"],
    "join": ["=3000G900J"],
    "put lines": ["=1000Gyy5000G700p"],
    "put a block": ["=1000G$\x16900khy5000G03P"],
    "put words": ["=4000Gyiw900p"],
    "upper case": ["=gggUG"],
    "block insert": ["=gg\x16GIzz\x1b"],
    "block append": ["=2000G\x163000jA,\x1b"],
    "add": ["=ggVGg\x01"],
    "dot": ["=100GAmore\x1b", "=".ljust(3001, "."), "=200Gdd" + "j." * 900],
    "macro": ["=10Gqqciwword\x1bjq2000@q"],
    "several cursors": ["silent! 1,2000g/0 the/normal! nQ", "=ggAmany\x1b"],
    "typed": ["=ggOone line\x1b"],
    "typed at many places": ["=" + "50jA typed\x1b" * 100],
    "undo of a substitute": [CHANGE, "undo"],
    "redo of a substitute": [CHANGE, "undo", "redo"],
    "undo of a sort": ["sort!", "undo"],
    "redo of a delete": ["500,6000d", "undo", "redo"],
    "undo of a move": ["5000,$m0", "undo"],
    "set lines": ["lua local t = vim.api.nvim_buf_get_lines(0, 0, -1, true) for i, l in ipairs(t) do t[i] = l:upper() end "
                  "vim.api.nvim_buf_set_lines(0, 0, -1, true, t)"],
    "set some lines": ["lua local t = {} for i = 1, 500 do t[i] = 'new ' .. i end vim.api.nvim_buf_set_lines(0, 2000, 2400, true, t)"],
    "set text": ["lua for i = 0, 17999, 2 do vim.api.nvim_buf_set_text(0, i, 0, i, 4, { 'LI', 'NE' }) end"],
    "setline": ["for i in range(1, 9000) | call setline(i, 's' .. i) | endfor"],
    "append": ["call append(4000, map(range(3000), '\"new \" .. v:val'))"],
    "fileformat": [CHANGE, "set fileformat=dos"],
    "fileencoding": ["%s/\ud55c\uae00/x/", "set fileencoding=latin1"],
    "write and change": [CHANGE, "write", "g/9 the/d _"],
    "read again and change": ["%d", "edit!", "%s/quick/slow/"],
    "two buffers": [CHANGE, "split other.txt", "%s/^/other /", "wincmd p"],
    "changed original": ["call writefile(['short'], 'big.txt')", CHANGE],
}


class Editor:
    def __init__(self, binary: Path | str, home: Path, *args: str, large: bool = False):
        extra = {"RVIM_LARGE_FILE_THRESHOLD": "65536"} if large else {}
        env = editor_env(binary, home, XDG_STATE_HOME=str(home / "state"), LC_ALL="en_US.UTF-8", **extra)
        # Blocks of swap files are as big as those of the file system, so all files are in `home`.
        self.session = EmbedSession([str(binary), "--clean", "-i", "NONE", "--embed", *args], env)
        self.request = self.session.request

    def __enter__(self) -> Editor:
        return self

    def __exit__(self, *_) -> None:
        self.session.proc.kill()
        self.session.proc.wait()

    def do(self, step: str) -> None:
        if step.startswith("="):
            self.request("nvim_feedkeys", [step[1:], "ntx", False], 60)
        else:
            self.request("nvim_command", [step], 60)

    def result(self) -> dict:
        return self.request("nvim_exec_lua", ["""return {
            text = vim.api.nvim_buf_get_lines(0, 0, -1, true), ff = vim.bo.ff, fenc = vim.bo.fenc }""", []], 60)


# An editor that is idle writes its swap file in one or more steps. Its own event loop runs this timer, so
# the turns count what it had time for, however slow the machine is. It looks at no line.
IDLE = """
local mark, swap, last, same = ..., vim.fn.swapname('%'), nil, 0
local timer = vim.uv.new_timer()
timer:start(0, 20, function()
  local stat = vim.uv.fs_stat(swap)
  local now = stat and ('%d.%d %d'):format(stat.mtime.sec, stat.mtime.nsec, stat.size)
  same = now and now == last and same + 1 or 0
  last = now
  if same == 25 then
    timer:close()
    vim.uv.fs_close(vim.uv.fs_open(mark, 'w', 420))
  end
end)
"""


def edited(binary: Path, home: Path, steps: list[str], how: str, large: bool) -> Editor:
    home.mkdir()
    (home / "big.txt").write_text(TEXT, encoding="utf-8")
    (home / "other.txt").write_text(TEXT.replace("fox", "dog")[:200_000], encoding="utf-8")
    idle = 50 if how == "idle" else 100_000
    count = 40 if how == "count" else 100_000
    editor = Editor(binary, home, "--cmd", f"cd {home}",
                    "--cmd", f"set updatetime={idle} updatecount={count} hidden", large=large)
    editor.request("nvim_ui_attach", [80, 24, {"rgb": True}], 30)
    editor.do(f"silent edit {home}/big.txt")
    for step in steps:
        editor.do(step)
    return editor


def ended(binary: Path, home: Path, steps: list[str], how: str, large: bool) -> None:
    with edited(binary, home, steps, how, large) as editor:
        if how == "TERM":
            editor.session.proc.send_signal(signal.SIGTERM)
            editor.session.proc.wait(30)
            return
        if how == "preserve":
            editor.do("silent preserve")
        else:
            editor.request("nvim_exec_lua", [IDLE, [str(home / "settled")]])
            if how == "count":
                editor.request("nvim_input", ["lh" * 30])
            limit = time.monotonic() + 60
            while not (home / "settled").exists():
                if time.monotonic() > limit:
                    raise TimeoutError("the swap file does not settle")
                time.sleep(0.02)
        editor.session.proc.send_signal(signal.SIGKILL)
        editor.session.proc.wait(30)


def is_unchanged(editor: Editor) -> bool:
    return not editor.request("nvim_get_option_value", ["modified", {}])


def difference(want: dict, got: dict) -> str | None:
    if got == want:
        return None
    left, right = want["text"], got["text"]
    wrong = sum(a != b for a, b in zip(left, right)) + abs(len(left) - len(right))
    at = next((i for i, (a, b) in enumerate(zip(left, right)) if a != b), min(len(left), len(right)))
    options = [(got[name], want[name]) for name in ("ff", "fenc") if got[name] != want[name]]
    return f"{wrong} of {len(left)} lines wrong, from line {at + 1}: {right[at:at + 1]} for {left[at:at + 1]} {options or ''}"


def check(name: str, how: str, want: dict, large: bool, scratch: Path) -> list[str]:
    title = f"{name}, {how}{', large file' if large else ''}"
    home = scratch / title.replace(" ", "-").replace(",", "")
    problems = []
    try:
        ended(BINARY, home, OPERATIONS[name], how, large)
        for reader in filter(None, (BINARY, NVIM)):
            with Editor(reader, home, "-n", "--headless", "--cmd", f"cd {home}",
                        "-c", f"silent! recover {home}/big.txt") as editor:
                if wrong := difference(want, editor.result()):
                    problems.append(f"{title}: recovered by {'this editor' if reader is BINARY else 'nvim'}: {wrong}")
    except (TimeoutError, RuntimeError, ConnectionError, queue.Empty) as error:
        problems.append(f"{title}: {type(error).__name__}: {error}")
    return problems


def main() -> int:
    names = sys.argv[2:] or list(OPERATIONS)
    with tempfile.TemporaryDirectory(prefix="swap-hard-end-") as scratch, ThreadPoolExecutor(4) as pool:
        scratch = Path(scratch).resolve()

        def wanted(name: str) -> tuple[dict, bool]:
            with edited(BINARY, scratch / f"want-{name.replace(' ', '-')}", OPERATIONS[name], "", False) as editor:
                return editor.result(), is_unchanged(editor)

        answers = dict(zip(names, pool.map(wanted, names)))
        want = {name: result for name, (result, _) in answers.items()}
        # SIGTERM removes the swap file of a buffer without changes.
        gone = {name for name, (_, unchanged) in answers.items() if unchanged}
        unchanged = TEXT.split("\n")[:-1]
        problems = [f"{name}: changes nothing" for name in names
                    if want[name]["text"] == unchanged and not name.startswith("undo")]
        runs = [(name, how, want[name], large, scratch) for name in names for large in (False, True)
                for how in (("idle", "TERM") if large else ENDS) if not (how == "TERM" and name in gone)]
        for found in pool.map(lambda run: check(*run), runs):
            problems += found
    for problem in problems:
        print("FAIL", problem)
    print(f"swap_file_hard_end_verify: {len(names)} operations, {len(runs)} hard ends, {len(problems)} problems")
    return bool(problems)


if __name__ == "__main__":
    sys.exit(main())
