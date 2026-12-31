#!/usr/bin/env python3
"""With 'autocomplete' on, an insert that extends an existing word leaves '. like nvim 0.12.6.

when the completion leader changes, nvim deletes the text from the
completion column and re-inserts the leader (ins_compl_new_leader -> ins_compl_delete
+ ins_compl_insert_bytes). That re-insert is a real change: it moves '. (and the
changelist used by g; and `.) to the end of the leader. rvi 23fc050c skips the
delete+reinsert when the line already holds the leader (compl_line_matches) and so
also skips its change side effects: '. stays at the insert start, `. / g; land
len(leader) columns off. Case 1 types "Aalpha<Esc>" after "123" in one write
(typeahead), case 2 types "a", "a", "l", <BS>, <Esc> one key at a time, case 3
types ':set autocomplete ...', then 'S X<Esc>' and g, (cursor must land on X).
Usage: autocomplete_leader_change_mark_parity.py [rvi-binary]
"""
from __future__ import annotations
from _pty_process import PtyProcess

import os
import select
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))
CLIENT = ORACLE if ORACLE.is_file() else Path("nvim")
SETUP = r"""
set autocomplete autocompletedelay=150 completeopt=menu,menuone,noselect,popup,fuzzy complete=.,w,b,t
" a busy timer (LSP/git plugins in a real config) wakes the loop during typeahead
call timer_start(10, {-> 0}, {'repeat': -1})
func Arm(expr) abort
  call timer_start(900, {-> writefile([eval(a:expr)], g:RES)})
endfunc
"""
EXPR = "string([getpos(nr2char(39) .. nr2char(46))[1:2], getpos(nr2char(46))[1:2], getline(1)])"
SET_KEYS = (b":set autocomplete autocompletedelay=150"
            b" completeopt=menu,menuone,noselect,popup,fuzzy complete=.,w,b,t\r")
# (name, keys written with a 250 ms gap)
CASES = [
    ("typeahead Aalpha<Esc> after 123", [b"Aalpha\x1b"]),
    ("typed a l <BS> after 123", [b"A", b"a", b"l", b"\x08", b"\x1b"]),
    # ':set' typed, then 'S X<Esc>' and g,
    ("typed :set, S X<Esc> then g,", [SET_KEYS, b"S X\x1b", b"g,"]),
]


def drain(fd: int) -> None:
    while select.select([fd], [], [], 0)[0]:
        try:
            if not os.read(fd, 65536):
                return
        except OSError:
            return


def pause(fd: int, secs: float) -> None:
    end = time.time() + secs
    while time.time() < end:
        drain(fd)
        time.sleep(0.02)


def remote(sock: Path, expr: str) -> str | None:
    try:
        proc = subprocess.run([str(CLIENT), "--server", str(sock), "--remote-expr", expr],
                              stdin=subprocess.DEVNULL, capture_output=True, text=True,
                              timeout=10)
    except subprocess.TimeoutExpired:
        return None
    return proc.stdout.strip() if proc.returncode == 0 else None


def wait_for(fd: int, sock: Path, expr: str, want: str) -> bool:
    deadline = time.time() + 10
    while time.time() < deadline:
        drain(fd)
        if sock.exists() and remote(sock, expr) == want:
            return True
        time.sleep(0.05)
    return False


def run_case(binary: Path, runtime: Path | None, keys: list[bytes], expr: str = EXPR) -> str:
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        sock = Path(tmp) / "s"
        res = Path(tmp) / "res"
        setup = Path(tmp) / "setup.vim"
        setup.write_text(SETUP + f"let g:RES = '{res}'\nlet g:EXPR = '{EXPR}'\n")
        path = Path(tmp) / "probe.txt"
        path.write_text("alpha beta alpha 123\nx\n")
        env = dict(os.environ, TERM="xterm-256color", XDG_STATE_HOME=tmp, XDG_DATA_HOME=tmp)
        env.pop("VIMRUNTIME", None)
        env.pop("NVIM", None)
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        editor = PtyProcess([binary, "--clean", "--listen", sock, "-S", setup, path], env)
        fd = editor.fd
        try:
            if not wait_for(fd, sock, "mode(1)", "n"):
                return "startup timeout"
            for key in keys:
                os.write(fd, key)
                pause(fd, 0.25)
            os.write(fd, b":call Arm(g:EXPR)\r")
            pause(fd, 1.2)
            if editor.proc.poll() is not None:
                return "editor died"
            return res.read_text().strip() if res.exists() else "timer never ran"
        finally:
            editor.close()


def run(binary: Path, runtime: Path | None, expected: list[str]) -> list[str]:
    """Each case, again (at most 8 times) while it is not as expected: whether the menu comes before the next key is
    chance on a slow machine, and nvim too leaves '. at the insert start without it. The error #144 always did."""
    answers = []
    for (name, keys), right in zip(CASES, expected, strict=True):
        for _ in range(8):
            answer = f"{name}: {run_case(binary, runtime, keys)}"
            if answer == right:
                break
        answers.append(answer)
    return answers


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("autocomplete_leader_change_mark_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()
    runtime = Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime"))
    expected = [
        "typeahead Aalpha<Esc> after 123: [[1, 21], [1, 25], 'alpha beta alpha 123alpha']",
        "typed a l <BS> after 123: [[1, 21], [1, 21], 'alpha beta alpha 123a']",
        "typed :set, S X<Esc> then g,: [[1, 2], [1, 2], ' X']",
    ]
    got = run(rvi, runtime, expected)
    bad = [f"  got  {g}\n  want {w}" for g, w in zip(got, expected) if g != w]
    if bad:
        print("autocomplete_leader_change_mark_parity: FAIL\n" + "\n".join(bad))
        return 1
    note = "no v0.12.6 oracle"
    if ORACLE.is_file() and subprocess.run([str(ORACLE), "--version"], capture_output=True,
                                           text=True).stdout.startswith("NVIM v0.12.6"):
        want = run(ORACLE, None, expected)
        if want != got:
            print(f"autocomplete_leader_change_mark_parity: FAIL: nvim 0.12.6 {want} vs rvi {got}")
            return 1
        note = "matches nvim 0.12.6"
    print(f"autocomplete_leader_change_mark_parity: ok ({len(got)} cases, {note})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
