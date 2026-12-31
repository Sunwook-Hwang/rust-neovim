#!/usr/bin/env python3
"""What is copied goes to the clipboard of the screen where a key was pressed last (docs/notes/v051-clipboard.md).

The screens are an RPC client that is no terminal, terminal screens that attach to one server, and the editor started in
a terminal. The clipboard of the machine is a directory (`__RVIM_TEST_CLIPBOARD`) and the terminal is a pty whose OSC 52
is read here: nothing touches the clipboard of the user. With `--clean` and `-u NONE` the results are the ones of nvim.

usage: clipboard_screens.py <binary> [--only TEXT]
"""

from __future__ import annotations

import argparse
import base64
import json
import os
import re
import select
import sys
import tempfile
import threading
import time
import traceback
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path
from _pty_process import PtyProcess, whole_test_deadline
from embed_input_flush_parity import EmbedSession

KOREAN = "가나다 😀👨‍👩‍👧 é"
MEGABYTE = 1024 * 1024
CASES: dict[str, Callable[[str, Path], None]] = {}


def case(function: Callable[[str, Path], None]) -> Callable[[str, Path], None]:
    CASES[function.__name__] = function
    return function


def same(what: str, got: object, wanted: object) -> None:
    if got != wanted:
        short = [repr(value)[:300] for value in (got, wanted)]
        raise AssertionError(f"{what}: {short[0]}, wanted {short[1]}")


def until(what: str, done: Callable[[], object], seconds: float = 20.0) -> object:
    end = time.monotonic() + seconds
    while not (result := done()):
        if time.monotonic() > end:
            raise AssertionError(f"{what}: not after {seconds:.0f} s")
        time.sleep(0.01)
    return result


class Screen(EmbedSession):
    """An editor with this RPC client as its screen, which says what is in its clipboard as `answer` tells."""

    def __init__(self, binary: str, home: Path, *args: str, takes_part: bool = True, **env: str) -> None:
        super().__init__([binary, "--embed", "-i", "NONE", "-n", *args], editor_env(binary, home, **env), capture_redraw=True)
        self.answer: Callable[[int], list | None] = lambda request: None
        self.answered = 0
        options = {"rgb": True, "ext_linegrid": True} | ({"rvim_clipboard": True} if takes_part else {})
        self.attach_ui(80, 24, options)

    def __enter__(self) -> Screen:
        return self

    def __exit__(self, *_: object) -> None:
        self.proc.kill()
        self.proc.wait(timeout=30)

    def events(self, name: str) -> list[list]:
        with self.flush_cond:
            batches = list(self.redraw_events)
        return [args for batch in batches for event in batch if event[0] == name for args in event[1:]]

    def copied(self) -> list[list]:
        """The events since the last call, once the editor waits for a key again."""
        self.request("nvim_get_mode", [])
        self.request("nvim_eval", ["1"])
        time.sleep(0.05)
        events = self.events("clipboard_set")
        with self.flush_cond:
            self.redraw_events.clear()
        return events

    def keys(self, *keys: str) -> None:
        for one in keys:
            self.request("nvim_input", [one])
            self.request("nvim_eval", ["1"])

    def lines(self, *lines: str) -> None:
        self.request("nvim_buf_set_lines", [0, 0, -1, False, list(lines)])
        self.request("nvim_win_set_cursor", [0, [1, 0]])

    def text(self) -> list[str]:
        return self.request("nvim_buf_get_lines", [0, 0, -1, False])

    def lua(self, code: str) -> object:
        return self.request("nvim_exec_lua", [code, []])

    def messages(self) -> str:
        return self.request("nvim_exec2", ["messages", {"output": True}])["output"]

    def paste(self, keys: str, answer: list | None) -> list[list]:
        """Types `keys` and gives `answer` to the first question. The questions."""
        self.request("nvim_input", [keys])
        if answer is not None:
            asked = until("the question for the clipboard", lambda: self.events("clipboard_get"))
            request = asked[0][1]
            self.request("nvim_ui_term_event", ["clipboard", [request, *answer]])
        self.request("nvim_eval", ["1"], timeout=20)
        questions = self.events("clipboard_get")
        with self.flush_cond:
            self.redraw_events.clear()
        return questions

    def outside_changed(self) -> None:
        """Tells the editor that this screen's clipboard changed outside of rvim."""
        self.request("nvim_ui_term_event", ["clipboard", [0, None, "changed"]])


class PeerScreen(EmbedSession):
    """A second RPC screen attached to an already-running editor server over a socket."""

    def __init__(self, socket: Path, takes_part: bool = True) -> None:
        bridge = (
            "import os,select,socket\n"
            f"s=socket.socket(socket.AF_UNIX)\ns.connect({str(socket)!r})\n"
            "while True:\n"
            " r,_,_=select.select([0,s],[],[])\n"
            " if 0 in r:\n"
            "  d=os.read(0,65536)\n"
            "  if not d: break\n"
            "  s.sendall(d)\n"
            " if s in r:\n"
            "  d=s.recv(65536)\n"
            "  if not d: break\n"
            "  mv=memoryview(d)\n"
            "  while mv:\n"
            "   n=os.write(1,mv)\n"
            "   mv=mv[n:]\n"
        )
        super().__init__(
            [sys.executable, "-c", bridge],
            os.environ.copy(),
            capture_redraw=True,
        )
        options = {"rgb": True, "ext_linegrid": True} | ({"rvim_clipboard": True} if takes_part else {})
        self.attach_ui(80, 24, options)

    def __enter__(self) -> PeerScreen:
        return self

    def __exit__(self, *_: object) -> None:
        self.proc.kill()
        self.proc.wait(timeout=30)

    def events(self, name: str) -> list[list]:
        with self.flush_cond:
            batches = list(self.redraw_events)
        return [args for batch in batches for event in batch if event[0] == name for args in event[1:]]

    def keys(self, *keys: str) -> None:
        for one in keys:
            self.request("nvim_input", [one])
            self.request("nvim_eval", ["1"])

    def outside_changed(self) -> None:
        self.request("nvim_ui_term_event", ["clipboard", [0, None, "changed"]])

    def paste(self, keys: str, answer: list | None) -> list[list]:
        self.request("nvim_input", [keys])
        if answer is not None:
            asked = until("the question for the clipboard", lambda: self.events("clipboard_get"))
            request = asked[0][1]
            self.request("nvim_ui_term_event", ["clipboard", [request, *answer]])
        self.request("nvim_eval", ["1"], timeout=20)
        questions = self.events("clipboard_get")
        with self.flush_cond:
            self.redraw_events.clear()
        return questions


class Terminal(PtyProcess):
    """An editor or a screen in a terminal, which answers questions and keeps what is copied."""

    def __init__(self, binary: str, home: Path, *args: str, holds: bytes | None = None, **env: str) -> None:
        env = {"TERM": "xterm-256color", "LANG": "en_US.UTF-8"} | env
        self.output = b""
        self.holds = holds
        self.reading = threading.Event()
        self.reading.set()
        self._seen = 0
        super().__init__([binary, *args], editor_env(binary, home, **env), cwd=home, size=(24, 80))
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self) -> None:
        while self.proc.poll() is None:
            self.reading.wait()
            try:
                if not select.select([self.fd], [], [], 0.05)[0]:
                    continue
                data = os.read(self.fd, 65536)
            except (OSError, ValueError):
                return
            before = len(self.output)
            self.output += data
            recent = self.output[max(0, before - 16):]
            if b"\x1b[c" in recent and self.output.count(b"\x1b[c") > self._seen:
                self._seen = self.output.count(b"\x1b[c")
                self.type(b"\x1b[?62;22c")
            if self.holds is not None and re.search(rb"\x1b\]52;[cp]?;\?(\x1b\\|\x07)", data):
                self.type(b"\x1b]52;c;" + base64.b64encode(self.holds) + b"\x1b\\")

    def type(self, keys: bytes | str) -> None:
        os.write(self.fd, keys.encode() if isinstance(keys, str) else keys)

    def copied(self) -> list[bytes]:
        """What OSC 52 brought here so far. A sequence that is not whole fails."""
        output = self.output
        found = re.findall(rb"\x1b\]52;([a-z]*);([^\x1b\x07?]*)(\x1b\\|\x07)", output)
        return [base64.b64decode(text, validate=True) for _, text, _ in found]


def yanked(screen: Screen, *keys: str) -> list[list]:
    screen.copied()
    screen.keys(*keys)
    return screen.copied()


@case
def yanks_go_to_a_screen_that_is_no_terminal(binary: str, home: Path) -> None:
    with Screen(binary, home) as screen:
        screen.lines("one two", KOREAN, "three")
        for what, keys, wanted in (
            ("a word", "yiw", ["one", "v"]),
            ("a line", "yy", ["one two\n", "V"]),
            ("two lines", "yj", [f"one two\n{KOREAN}\n", "V"]),
            ("a block", "gg0<C-v>jy", ["on\n가\n", "\x162"]),
            (":yank", ":3yank<CR>", ["three\n", "V"]),
            ("Korean and emoji", "jvg_y", [KOREAN, "v"]),
            ('"+', '"+yiw', ["가나다", "v"]),
        ):
            same(what, yanked(screen, keys), [["clipboard", *wanted]])
        same('"*', yanked(screen, '"*yiw'), [["primary", "가나다", "v"]])
        screen.request("nvim_call_function", ["setreg", ["+", "set\n", "l"]])
        same("setreg()", screen.copied(), [["clipboard", "set\n", "V"]])
        screen.request("nvim_exec2", [r'call setline(3, "a\xffb")', {}])
        same("a byte that is no UTF-8", yanked(screen, "Gyy"), [["clipboard", "a\ufffdb\n", "V"]])
        screen.lines("a\0b", KOREAN)
        same("a NUL", yanked(screen, "yy"), [["clipboard", "a\0b\n", "V"]])
        screen.keys("jgg0j0")
        same("a macro copies once", yanked(screen, ":for i in range(9) | exe 'normal! yiw' | endfor<CR>"), [["clipboard", "가나다", "v"]])


@case
def a_program_in_a_terminal_buffer(binary: str, home: Path) -> None:
    with Screen(binary, home) as screen:
        text = base64.b64encode(f"{KOREAN}\nb".encode()).decode()
        screen.lua(f"vim.cmd.new() vim.fn.jobstart({{'printf', '\\27]52;c;{text}\\7'}}, {{term = true}})")
        until("the text", lambda: screen.events("clipboard_set"))
        same("as a yank", screen.copied(), [["clipboard", f"{KOREAN}\nb", "v"]])


@case
def the_rest_leaves_the_clipboard_alone(binary: str, home: Path) -> None:
    # 'clipboard' was never set.
    with Screen(binary, home) as screen:
        screen.lines("one two", "three", "four", "five", "six", "seven")
        for keys in ("dd", "x", "cwnew<Esc>", '"ayy', '"Ayy', '""yy', "vd", "Vjd", "s1<Esc>", "D", "p", "P"):
            same(keys, yanked(screen, keys), [])
        screen.lines("yanked", "gone")
        same("one event", len(yanked(screen, "yy")), 1)
        same("p asks nobody", screen.paste("jddp", None), [])
        same("p puts what was deleted", screen.text(), ["yanked", "gone"])


# What a user types, `OUT` where another program copies "out" and "out*" meanwhile.
OUT = object()
SEQUENCES: tuple[tuple[object, ...], ...] = (
    ("yy",),
    ("yiw",),
    ("dd",),
    ("x",),
    ("D",),
    ("cwnew\x1b",),
    ("s1\x1b",),
    ("Vjd",),
    ('"ayy',),
    ('"add',),
    ('"_dd',),
    ('""yy',),
    ('"+yy',),
    ('"*yy',),
    ('"+dd',),
    ("ddp",),
    ("xp",),
    ("yyp",),
    ("ddu",),
    ("yyjdd.p",),
    ("yiwwviwp",),
    ("yiwwviwP",),
    ("yiwjviwpjviwp",),
    (":g/e/d\r",),
    (":g/e/normal yy\r",),
    (":2yank\r",),
    (":2delete\rp",),
    ("yy:put\r",),
    ('yiwA \x12"\x1b',),
    ("yy", OUT, "p"),
    ("yiw", OUT, "P"),
    ("dd", OUT, "p"),
    ("dd", OUT, "3p"),
    ("yiw", OUT, "wviwp"),
    ("yy", OUT, "pjp"),
    ("yy", OUT, "p."),
    ('"ayy', OUT, "p"),
    ('"ayy', OUT, '"ap'),
    ("yy", OUT, '""p'),
    ("yy", OUT, '"+p'),
    ("yy", OUT, '"*p'),
    ("yy", OUT, '"0p'),
    ('"_dd', OUT, "p"),
    ("yy", OUT, ":put\r"),
    ("yiw", OUT, 'A \x12"\x1b'),
    ("yy", OUT, "ddp"),
)
STATE = """
function! ShowState(file) abort
  let s:names = ['"', '0', '1', '2', '-', 'a']
  call writefile([json_encode([getline(1, '$'), getpos('.'), v:register, map(copy(s:names), '[v:val, getreg(v:val), getregtype(v:val)]'), v:errmsg])], a:file . '.part')
  call rename(a:file . '.part', a:file)
endfunction
function! StartAgain() abort
  silent %delete _
  call setline(1, ['one two', 'three four', 'five', 'six', 'seven e'])
  call cursor(1, 1)
  for name in ['0', '1', '2', '-', 'a']
    call setreg(name, 'reg' . name)
  endfor
  call setreg('"', 'unnamed')
  let v:errmsg = ''
endfunction
"""


def typed_in(binary: str, provider: bool, home: Path, commands: str, sequences: tuple[tuple[object, ...], ...]) -> list[list]:
    """Types `sequences` in one editor in a terminal. The state of the editor and both clipboards after each.

    rvim uses the clipboard of the screen, and nvim (`provider`) a `g:clipboard` of commands for the same two files."""
    home.mkdir()
    board = home / "board"
    board.mkdir()
    if provider:
        commands += "\nlet g:clipboard = #{name: 'files', cache_enabled: 0, copy: {'+': ['tee', $BOARD . '/clipboard'], '*': ['tee', $BOARD . '/primary']}, paste: {'+': ['cat', $BOARD . '/clipboard'], '*': ['cat', $BOARD . '/primary']}}"
    (home / "keys.vim").write_text(commands + STATE, encoding="utf-8")
    (home / "text").write_text("", encoding="utf-8")
    results: list[list] = []
    with in_terminal(binary, home, "source keys.vim", "set noswapfile", BOARD=str(board), __RVIM_TEST_CLIPBOARD=str(board)) as editor:

        def hold(clipboard: str, primary: str) -> None:
            time.sleep(0.12)  # What was copied before arrives.
            (board / "clipboard").write_text(clipboard, encoding="utf-8")
            (board / "primary").write_text(primary, encoding="utf-8")
            time.sleep(0.12)  # Longer than the time between two looks at the clipboard.

        for number, sequence in enumerate(sequences):
            editor.type(":silent call StartAgain()\r")
            hold("before", "before*")
            for keys in sequence:
                if keys is OUT:
                    hold("out", "out*")
                else:
                    editor.type(keys)
            time.sleep(0.15)
            held = [(board / name).read_text(encoding="utf-8") for name in ("clipboard", "primary")]
            state = home / f"state-{number}"
            editor.type(f":silent call ShowState('{state.name}')\r")
            until(f"the state after {sequence}", state.exists)
            results.append([held, json.loads(state.read_text(encoding="utf-8"))])
        editor.type(":qa!\r")
        same("the exit", editor.proc.wait(timeout=30), 0)
    return results


def as_nvim(binary: str, home: Path, runs: dict[str, tuple[str, tuple[tuple[object, ...], ...]]]) -> None:
    """Each run, commands and what is typed then, in nvim and in rvim at the same time."""
    programs = (oracle_path(), True), (binary, False)
    with ThreadPoolExecutor(6) as pool:
        jobs = [
            pool.submit(typed_in, *program, home / f"{at}-{'nvim' if program[1] else 'rvim'}", *run)
            for at, run in enumerate(runs.values())
            for program in programs
        ]
        done = [job.result() for job in jobs]
    wrong = [
        f"{name}: {[key if key is not OUT else 'OUT' for key in keys]}: {ours}, nvim {theirs}"
        for at, (name, (_, sequences)) in enumerate(runs.items())
        for keys, theirs, ours in zip(sequences, done[2 * at], done[2 * at + 1], strict=True)
        if ours != theirs
    ]
    if wrong:
        raise AssertionError(f"{len(wrong)} differ:\n  " + "\n  ".join(line[:600] for line in wrong[:8]))


@case
def a_clipboard_option_is_followed_as_in_nvim(binary: str, home: Path) -> None:
    halves = SEQUENCES[::2], SEQUENCES[1::2]
    settings = {
        "empty": "set clipboard=",
        "unnamed": "set clipboard=unnamed",
        "unnamedplus": "set clipboard=unnamedplus",
        "both": "set clipboard=unnamed,unnamedplus",
    }
    runs = {f"{name} {half}": (setting, halves[half]) for name, setting in settings.items() for half in (0, 1)}
    # Set after the start, as kickstart does.
    later = ("lua vim.schedule(function() vim.opt.clipboard:append('unnamedplus') end)", (("dd",), ("yy", OUT, "p")))
    as_nvim(binary, home, {**runs, "later": later})


@case
def maps_that_delete_into_the_black_hole(binary: str, home: Path) -> None:
    def maps(*lines: str) -> str:
        return "\n".join(("set clipboard=unnamedplus", "let mapleader = ' '", *lines))

    as_nvim(
        binary,
        home,
        {
            "d": (maps('noremap d "_d'), (("yyjddp",), ("yy", OUT, "jddp"), ("yyjdd.p",), ("yyVjdp",))),
            "x, c, D, C, s": (
                maps('noremap x "_x', 'noremap c "_c', 'nnoremap D "_D', 'nnoremap C "_C', 'nnoremap s "_s'),
                (("yiwjxp",), ("yiwjcwNEW\x1bp",), ("yiwjlDp",), ("yiwjlCx\x1bp",), ("yiwjsx\x1bp",)),
            ),
            "<Space>d, <Space>x": (maps('noremap <Leader>d "_d', 'noremap <Leader>x "+d'), (("yyj ddp",), (" xdp",), ("ddp",))),
            "visual p": (maps('xnoremap p "_dP'), (("yiwjviwpjviwp",), ("yiw", OUT, "jviwpjviwp"))),
            "visual P": (maps("xnoremap p P"), (("yiwjviwpjviwp",), ("yiw", OUT, "jviwpjviwp"))),
        },
    )


@case
def a_deletion_is_put_at_once_where_a_terminal_has_the_clipboard(binary: str, home: Path) -> None:
    (home / "init.vim").write_text("set clipboard=unnamedplus\n")

    def started(**env: str) -> Terminal:
        (home / "text").write_text("one\ntwo\nthree\n", encoding="utf-8")
        return in_terminal(binary, home, "source init.vim", **env)

    # herdr on this machine writes the deletion into the clipboard later.
    board = home / "board"
    board.mkdir()
    (board / "clipboard").write_text("old text", encoding="utf-8")
    with started(HERDR_ENV="1", __RVIM_TEST_CLIPBOARD=str(board)) as editor:
        editor.type("ddp")
        until("the deletion", editor.copied)
        same("by OSC 52", editor.copied(), [b"one\n"])
        time.sleep(1.2)
        (board / "clipboard").write_text("from a browser\n", encoding="utf-8")
        editor.type("p:wq\r")
        same("the exit", editor.proc.wait(timeout=30), 0)
    same("herdr", (home / "text").read_text(encoding="utf-8"), "two\none\nfrom a browser\nthree\n")
    # Over SSH nobody is asked: a terminal may ask its user, or never answer.
    for terminal in ({"TERM_PROGRAM": "ghostty"}, {}, {"HERDR_ENV": "1"}):
        with started(SSH_TTY="/dev/none", __RVIM_TEST_CLIPBOARD=str(home / "none"), **terminal) as editor:
            start = time.monotonic()
            editor.type("ddpjddp:wq\r")
            same("the exit", editor.proc.wait(timeout=30), 0)
            same(f"no wait {terminal}", time.monotonic() - start < 0.9, True)
            same("copied", editor.copied()[-1:], [b"three\n"])
            same("no question", re.findall(rb"\x1b\]52;[cp]?;\?", editor.output), [])
            same("no message", b"clipboard" in editor.output, False)
        same(f"SSH {terminal}", (home / "text").read_text(encoding="utf-8"), "two\none\nthree\n")


@case
def a_silent_terminal_loses_no_text(binary: str, home: Path) -> None:
    for option in ("", "set clipboard=", "set clipboard=unnamedplus"):
        (home / "text").write_text("one\ntwo\n", encoding="utf-8")
        with in_terminal(binary, home, option or "\" never set", SSH_TTY="/dev/none", HERDR_ENV="1") as editor:
            editor.type('"+yyj"+p"+p:wq\r')
            same("the exit", editor.proc.wait(timeout=30), 0)
        same(f'"+yy "+p {option}', (home / "text").read_text(encoding="utf-8"), "one\ntwo\none\none\n")


@case
def a_clipboard_option_on_a_screen_that_is_no_terminal(binary: str, home: Path) -> None:
    with Screen(binary, home, "--cmd", "set clipboard=") as screen:
        screen.lines("one", "two")
        same("empty: nothing without a register", yanked(screen, "yy", "dd", "u"), [])
        same('empty: "+', yanked(screen, '"+yy'), [["clipboard", "one\n", "V"]])
        screen.outside_changed()
        same("empty: p asks nobody", screen.paste("p", None), [])
        screen.request("nvim_set_option_value", ["clipboard", "unnamedplus", {}])
        screen.lines("one", "two")
        same("unnamedplus: a deletion", yanked(screen, "dd"), [["clipboard", "one\n", "V"]])
        same("a macro copies once", yanked(screen, ":for i in range(9) | exe 'normal! yiw' | endfor<CR>"), [["clipboard", "two", "v"]])
        same("p asks, and says that no register was named", [[q[0], q[2]] for q in screen.paste("p", ["OUT", None])], [["clipboard", False]])
        same("p puts it", screen.text(), ["tOUTwo"])
        same('"+p was named', [[q[0], q[2]] for q in screen.paste('"+p', ["X", None])], [["clipboard", True]])
        screen.keys("yy")
        screen.paste("p", [None, "no"])
        same("without an answer the own text, and no message", [screen.text()[1], "no" in screen.messages()], [screen.text()[0], False])
        screen.request("nvim_set_option_value", ["clipboard", "unnamed,unnamedplus", {}])
        screen.lines("one")
        same("both", yanked(screen, "yy"), [["clipboard", "one\n", "V"], ["primary", "one\n", "V"]])
        for command in ("set clipboard&", "set clipboard= | set all&"):
            screen.request("nvim_exec2", [command, {}])
            screen.lines("one", "two")
            same(f"{command}: as if it was never set", [yanked(screen, "yy"), yanked(screen, "dd")], [[["clipboard", "one\n", "V"]], []])


@case
def a_config_that_sends_osc_52_with_unnamedplus(binary: str, home: Path) -> None:
    hook = "autocmd TextYankPost * lua require('vim.ui.clipboard.osc52').copy('+')(vim.v.event.regcontents)"
    (home / "text").write_text("one\ntwo\n", encoding="utf-8")
    with in_terminal(binary, home, "set clipboard=unnamedplus", hook, SSH_TTY="/dev/none") as editor:
        for count, keys in enumerate(("yy", "dd"), 1):
            editor.type(keys)
            until("the text", lambda count=count: len(editor.copied()) >= count)
            time.sleep(0.2)
            same(f"{keys} once", len(editor.copied()), count)


@case
def a_megabyte(binary: str, home: Path) -> None:
    with Screen(binary, home) as screen:
        line = KOREAN * 40
        count = MEGABYTE // len(line.encode()) + 1
        screen.lines(*[line] * count)
        same("the whole text", yanked(screen, "yG"), [["clipboard", f"{line}\n" * count, "V"]])


@case
def the_editor_ends_when_the_screen_has_it(binary: str, home: Path) -> None:
    line = KOREAN * 40
    count = MEGABYTE // len(line.encode()) + 1
    for reads in (True, False):
        with Screen(binary, home) as screen:
            screen.lines(*[line] * count)
            screen.copied()
            with screen.flush_cond:  # The reader of the screen waits for this with the next event.
                screen.notify("nvim_input", ["yG:q!\r"])
                start = time.monotonic()
                time.sleep(1)
                ended = screen.proc.poll()
                if not reads:
                    same("a screen that reads nothing does not hold it", screen.proc.wait(timeout=20), 0)
                    same("for long", time.monotonic() - start < 10, True)
            if reads:
                same("it waits", ended, None)
                same("the exit", screen.proc.wait(timeout=20), 0)
                until("the text", lambda: screen.events("clipboard_set"))
                same("all of it", screen.events("clipboard_set"), [["clipboard", f"{line}\n" * count, "V"]])


@case
def pasting_from_outside(binary: str, home: Path) -> None:
    with Screen(binary, home) as screen:
        for text, wanted in ((KOREAN, ["one" + KOREAN]), ("a\nb\n", ["one", "a", "b"]), ("a\nb", ["onea", "b"])):
            screen.lines("one")
            questions = screen.paste('$"+p', [text, None])
            same("one question", [question[0] for question in questions], ["clipboard"])
            same(repr(text), screen.text(), wanted)
        screen.lines("one")
        screen.paste('$"+p', ["a\0b", None])
        same("a NUL", screen.text(), ["onea\0b"])
        screen.lines("ab", "cd")
        same("a block", yanked(screen, "<C-v>jy"), [["clipboard", "a\nc\n", "\x161"]])
        screen.paste('$"+p', ["a\nc\n", None])
        same("the own block is one again", screen.text(), ["aba", "cdc"])
        screen.lines("one")
        screen.keys("yy")
        screen.copied()
        screen.paste('"+p', [None, "the reason"])
        same("the last yank instead, as nvim without a provider", screen.text(), ["one", "one"])
        same("and that is told", "the reason: the last yank is used" in screen.messages(), True)
        screen.paste('"+p', ["", None])
        same("an empty clipboard puts nothing", screen.text(), ["one", "one"])
        screen.request("nvim_ui_term_event", ["clipboard", [0, None, "too large"]])
        until("the message of the screen", lambda: "too large" in screen.messages())


@case
def a_screen_that_does_not_answer(binary: str, home: Path) -> None:
    with Screen(binary, home) as screen:
        screen.lines("one")
        screen.request("nvim_input", ['"+p'])
        until("the question", lambda: screen.events("clipboard_get"))
        time.sleep(1.5)
        screen.request("nvim_input", ["<C-c>"])
        start = time.monotonic()
        same("the editor goes on", screen.request("nvim_eval", ["6"], timeout=20), 6)
        same("CTRL-C ends the wait", time.monotonic() - start < 4, True)
        same("and asks for no key", screen.request("nvim_get_mode", []), {"mode": "n", "blocking": False})
        start = time.monotonic()
        same("getreg() ends", screen.request("nvim_eval", ["getreg('+')"], timeout=20), "")
        same("after ten seconds", time.monotonic() - start < 14, True)
        screen.copied()
        start = time.monotonic()
        same("no question", screen.paste(':let g:text = getreg("+")<CR>', None), [])
        same("then it is not asked again", time.monotonic() - start < 0.8, True)


@case
def an_own_provider_keeps_the_clipboard(binary: str, home: Path) -> None:
    provider = """
      Calls = {}
      local function copy(name) return function(lines) table.insert(Calls, {name, lines}) end end
      vim.g.clipboard = {name = 'own', copy = {['+'] = copy('+'), ['*'] = copy('*')},
        paste = {['+'] = function() return {'own'} end, ['*'] = function() return {'own'} end}}
    """
    with Screen(binary, home, "--cmd", f"lua {' '.join(provider.split())}") as screen:
        screen.lines("one")
        same("no event", yanked(screen, "yy", '"+yy'), [])
        same("the provider", screen.lua("return Calls"), [["+", ["one", ""]]])
        same("'clipboard' as in nvim", yanked(screen, ":set clipboard=unnamedplus<CR>", "yy"), [])
        same("the provider again", len(screen.lua("return Calls")), 2)
        same("and to paste", screen.paste('"+p', None), [])
        same("from the provider", screen.text(), ["oownne"])


@case
def a_config_that_sends_osc_52_itself(binary: str, home: Path) -> None:
    hook = """
      vim.api.nvim_create_autocmd('TextYankPost', {callback = function()
        local event = vim.v.event
        if event.operator ~= 'y' or event.regname ~= '' then return end
        SEND
      end})
    """
    osc52 = "require('vim.ui.clipboard.osc52').copy('+')(event.regcontents)"
    sequence = r"'\27]52;c;' .. vim.base64.encode(table.concat(event.regcontents, '\n')) .. '\7'"
    for what, send in (
        ("at once", osc52),
        ("scheduled", f"vim.schedule(function() {osc52} end)"),
        ("to stderr", f"vim.api.nvim_chan_send(vim.v.stderr, {sequence})"),
        ("scheduled twice", f"vim.schedule(function() vim.schedule(function() {osc52} end) end)"),
    ):
        with Screen(binary, home, "--cmd", f"lua {' '.join(hook.replace('SEND', send).split())}") as screen:
            screen.lines("one")
            same(f"{what}: no second copy", yanked(screen, "yy"), [])
            same(f"{what}: others are copied", yanked(screen, '"+yiw'), [["clipboard", "one", "v"]])
    with Screen(binary, home, "--cmd", "lua vim.api.nvim_create_autocmd('TextYankPost', {callback = function() vim.hl.on_yank() end})") as screen:
        screen.lines("one")
        same("another hook changes nothing", yanked(screen, "yy"), [["clipboard", "one\n", "V"]])


@case
def dragging_the_mouse(binary: str, home: Path) -> None:
    with Screen(binary, home) as screen:

        def mouse(action: str, row: int, column: int) -> None:
            screen.request("nvim_input_mouse", ["left", action, "", 0, row, column])
            screen.request("nvim_eval", ["1"])

        screen.request("nvim_exec2", ["set number mouse=a", {}])
        screen.lines("one two", KOREAN)
        screen.keys("yiw")
        same("the yank", screen.copied(), [["clipboard", "one", "v"]])
        for action, row, column in (("press", 0, 8), ("drag", 0, 9), ("drag", 1, 6), ("release", 1, 6)):
            mouse(action, row, column)
        same("the text without the numbers", screen.copied(), [["clipboard", "two\n가나", "v"]])
        same("no register", screen.request("nvim_eval", ["[@\", @0]"]), ["one", "one"])
        same("the selection stays", screen.request("nvim_get_mode", [])["mode"], "v")
        screen.keys("p")
        same("p over it puts the yank", screen.text()[0].startswith("one one"), True)
        screen.keys("u")
        screen.copied()
        for action, row, column in (("press", 0, 8), ("release", 0, 8)):
            mouse(action, row, column)
        same("a click copies nothing", screen.copied(), [])
        for option in ("", "unnamedplus"):
            screen.request("nvim_set_option_value", ["clipboard", option, {}])
            for action, row, column in (("press", 0, 8), ("drag", 0, 9), ("drag", 1, 6), ("release", 1, 6)):
                mouse(action, row, column)
            same(f"nothing with clipboard={option}, as in nvim", screen.copied(), [])
            same("the text is selected", screen.request("nvim_get_mode", [])["mode"], "v")
            screen.keys("<Esc>")


@case
def clean_is_like_nvim(binary: str, home: Path) -> None:
    def run(program: str, *args: str, **more: bool) -> list:
        # Where the fake pbcopy keeps its text belongs to one environment.
        with Screen(program, home, *args, **more) as screen:
            screen.lines("one two", KOREAN, "three")
            results: list = []
            for option in ("", "unnamed", "unnamedplus"):
                screen.request("nvim_set_option_value", ["clipboard", option, {}])
                for keys in ("yy", "yiw", "jyy", "dd", "x", '"ayy', '"+yy', "p", '"+p', '"*P', "<C-v>jly", "P", "u"):
                    screen.keys(keys)
                    state = "[getline(1, '$'), getreg('+', 1, 1), getregtype('+'), getreg('\"', 1, 1), getreg('*')]"
                    results.append([option, keys, screen.request("nvim_eval", [state])])
            results.append(screen.request("nvim_eval", ["exists('*provider#clipboard#Call')"]))
            same("no event", screen.events("clipboard_set") + screen.events("clipboard_get"), [])
            return results

    for args in (("--clean",), ("-u", "NONE")):
        wanted = run(oracle_path(), *args, takes_part=False)
        same(f"rvim {args}", run(binary, *args), wanted)


@case
def a_screen_that_does_not_take_part(binary: str, home: Path) -> None:
    with Screen(binary, home, takes_part=False) as screen:
        screen.lines("one")
        screen.keys("yy")
        same("no event", screen.copied(), [])
        screen.keys('"+yy')
        same("the provider of nvim", screen.request("nvim_eval", ["[getreg('+'), exists('*provider#clipboard#Call')]"]), ["one\n", 1])


@case
def two_terminal_screens(binary: str, home: Path) -> None:
    socket = home / "s"
    with Screen(binary, home, "--listen", str(socket)) as server:
        server.lines(KOREAN, "second")
        until("the socket", socket.exists)
        env = {"SSH_TTY": "/dev/none"}
        remote = ("--remote-ui", "--server", str(socket))
        with Terminal(binary, home, *remote, **env) as one, Terminal(binary, home, *remote, **env) as two:
            until("both screens", lambda: len(server.request("nvim_list_uis", [])) == 3)
            until("both have the text", lambda: b"second" in one.output and b"second" in two.output)
            time.sleep(0.3)
            server.copied()
            one.type("yy")
            until("the first screen", one.copied)
            two.type("jyy")
            until("the second screen", two.copied)
            time.sleep(0.2)
            same("the first one", one.copied(), [f"{KOREAN}\n".encode()])
            same("the second one", two.copied(), [b"second\n"])
            same("the one without a key", server.copied(), [])
            server.keys("yiw")
            same("until it has one", server.copied(), [["clipboard", "second", "v"]])


def in_terminal(binary: str, home: Path, *commands: str, **more: object) -> Terminal:
    commands += ("autocmd VimEnter * call writefile([], 'ready')",)
    (home / "ready").unlink(missing_ok=True)
    args = [part for command in commands for part in ("--cmd", command)]
    terminal = Terminal(binary, home, "-i", "NONE", "-n", *args, "text", **more)
    until("the editor", (home / "ready").exists)
    time.sleep(0.2)
    return terminal


@case
def the_clipboard_of_this_machine(binary: str, home: Path) -> None:
    line = KOREAN * 40
    whole = f"{line}\n" * (MEGABYTE // len(line.encode()) + 1)
    clipboard = home / "clipboard"
    for text, keys in ((f"{KOREAN}\nlast\n", "yj:q\r"), (whole, "yG:q\r")):
        (home / "text").write_text(text, encoding="utf-8")
        with in_terminal(binary, home, __RVIM_TEST_CLIPBOARD=str(clipboard)) as editor:
            editor.type(keys)
            same("the exit", editor.proc.wait(timeout=30), 0)
            same("no escape code", editor.copied(), [])
        same("copied before the end", (clipboard / "clipboard").read_text(encoding="utf-8"), text)
    (home / "text").write_text("one\n", encoding="utf-8")
    (clipboard / "clipboard").write_text(KOREAN, encoding="utf-8")
    with in_terminal(binary, home, __RVIM_TEST_CLIPBOARD=str(clipboard)) as editor:
        editor.type('$"+p:wq\r')
        same("the exit", editor.proc.wait(timeout=30), 0)
    same("pasted", (home / "text").read_text(encoding="utf-8"), f"one{KOREAN}\n")


@case
def the_clipboard_behind_the_terminal(binary: str, home: Path) -> None:
    line = KOREAN * 40
    whole = f"{line}\n" * (MEGABYTE // len(line.encode()) + 1)
    (home / "text").write_text(whole, encoding="utf-8")
    fake = home / "clipboard"
    here = {"SSH_TTY": "/dev/none", "__RVIM_TEST_CLIPBOARD": str(fake)}
    with in_terminal(binary, home, **here, TERM_PROGRAM="ghostty") as editor:
        editor.reading.clear()
        editor.type("yG")
        time.sleep(0.5)
        editor.type(":call writefile(['typed'], 'typed')\r")
        until("keys work while the terminal takes nothing", (home / "typed").exists)
        editor.reading.set()
        until("the text", editor.copied)
        same("all of it", editor.copied(), [whole.encode()])
        editor.type("gg:q\r")
        same("the exit", editor.proc.wait(timeout=30), 0)
    same("not in the clipboard of this machine", fake.exists() and any(fake.iterdir()), False)
    with in_terminal(binary, home, **here, HERDR_ENV="1") as editor:
        editor.type("yG")
        until("a message", lambda: b"over the 192 KB" in editor.output)
        same("nothing is cut and sent", editor.copied(), [])
        editor.type("yy")
        until("a line fits", editor.copied)
        same("the line", editor.copied(), [f"{line}\n".encode()])
    (home / "text").write_text("one\n", encoding="utf-8")
    with in_terminal(binary, home, holds=KOREAN.encode() * 3000, **here) as editor:
        editor.type('$"+p:wq\r')
        same("the exit", editor.proc.wait(timeout=30), 0)
    same("the terminal answered", (home / "text").read_text(encoding="utf-8"), f"one{KOREAN * 3000}\n")


@case
def dragging_in_a_terminal(binary: str, home: Path) -> None:
    (home / "text").write_text("one two\nthree\n", encoding="utf-8")
    with in_terminal(binary, home, "set mouse=a number", SSH_TTY="/dev/none") as editor:
        for code in ("0;9;1M", "32;10;1M", "32;11;1M", "0;11;1m"):
            editor.type(f"\x1b[<{code}")
            time.sleep(0.1)
        until("the text", editor.copied)
        same("without the numbers", editor.copied(), [b"two"])


@case
def a_config_in_a_terminal_sends_once(binary: str, home: Path) -> None:
    (home / "text").write_text("one\n", encoding="utf-8")
    hook = (
        "lua vim.api.nvim_create_autocmd('TextYankPost', {callback = function() "
        "require('vim.ui.clipboard.osc52').copy('+')(vim.v.event.regcontents) end})"
    )
    for commands in ((), (hook,)):
        with in_terminal(binary, home, *commands, SSH_TTY="/dev/none") as editor:
            editor.type("yy")
            until("the text", editor.copied)
            time.sleep(0.5)
            same(f"{len(commands)} hooks", [text.rstrip(b"\n") for text in editor.copied()], [b"one"])


@case
def plain_p_puts_newest_inside_or_outside(binary: str, home: Path) -> None:
    with Screen(binary, home) as screen:
        # 1. dd then p: asks nobody and puts the deleted line.
        screen.lines("first", "second")
        same("dd then p asks nobody", screen.paste("ddp", None), [])
        same("dd then p puts deleted", screen.text(), ["second", "first"])

        # 2. outside copy then p, P, gp, gP, ]p, user mapping ending in p, and . repeat.
        screen.lines("  base")
        screen.outside_changed()
        same("p asks once", [q[0] for q in screen.paste("$p", ["OUT", None])], ["clipboard"])
        same("p puts outside", screen.text(), ["  baseOUT"])
        same(". repeats outside", [q[0] for q in screen.paste(".", ["OUT", None])], ["clipboard"])
        same(". put outside again", screen.text(), ["  baseOUTOUT"])

        screen.lines("ab")
        same("P puts before cursor", [q[0] for q in screen.paste("0P", ["X", None])], ["clipboard"])
        same("P result", screen.text(), ["Xab"])
        same("gp puts and moves end", [q[0] for q in screen.paste("$gp", ["Y", None])], ["clipboard"])
        same("gp result", screen.text(), ["XabY"])
        same("gP puts before", [q[0] for q in screen.paste("0gP", ["Z", None])], ["clipboard"])
        same("gP result", screen.text(), ["ZXabY"])

        screen.lines("    indented")
        same("]p indents linewise", [q[0] for q in screen.paste("]p", ["new\n", None])], ["clipboard"])
        same("]p result", screen.text(), ["    indented", "    new"])

        # User mapping ending in p counts as typed.
        screen.request("nvim_exec2", ["nnoremap ,p p", {}])
        screen.lines("m")
        same("mapped p asks", [q[0] for q in screen.paste(",p", ["MAP", None])], ["clipboard"])
        same("mapped p result", screen.text(), ["mMAP"])

        # 3. outside copy, dd, p: dd clears outside flag; p asks nobody and puts deleted line.
        screen.lines("keep", "gone")
        screen.outside_changed()
        screen.keys("jdd")
        same("outside then dd then p asks nobody", screen.paste("p", None), [])
        same("outside then dd then p puts deleted", screen.text(), ["keep", "gone"])
        # . after own-register p repeats own register even if outside changes later.
        screen.outside_changed()
        same(". after own p asks nobody", screen.paste(".", None), [])
        same(". after own p repeats deleted", screen.text(), ["keep", "gone", "gone"])

        # setreg to unnamed register clears outside flag too.
        screen.lines("a")
        screen.outside_changed()
        screen.request("nvim_call_function", ["setreg", ['"', "SET"]])
        same("setreg clears outside", screen.paste("$p", None), [])
        same("setreg text put", screen.text(), ["aSET"])

        # 4. yank, outside copy, p, p: both p's put outside; unnamed register stays the yank.
        screen.lines("yanked")
        screen.keys("yy")
        screen.copied()
        screen.outside_changed()
        same("first p asks", [q[0] for q in screen.paste("p", ["outside\n", None])], ["clipboard"])
        same("second p asks", [q[0] for q in screen.paste("p", ["outside\n", None])], ["clipboard"])
        same("both puts outside", screen.text(), ["yanked", "outside", "outside"])
        same('unnamed register stays yank', screen.request("nvim_eval", ['getreg(\'"\')']), "yanked\n")


@case
def plain_p_visual_and_unnamed_register(binary: str, home: Path) -> None:
    with Screen(binary, home) as screen:
        screen.lines("alpha beta gamma")
        screen.keys("yiw")
        screen.copied()
        screen.outside_changed()
        # Visual p over "alpha" puts "OUT" and leaves "alpha" in the unnamed register.
        same("visual p asks", [q[0] for q in screen.paste("viwp", ["OUT", None])], ["clipboard"])
        same("visual p replaced selection", screen.text(), ["OUT beta gamma"])
        same('unnamed holds replaced text', screen.request("nvim_eval", ['getreg(\'"\')']), "alpha")
        # Next plain p asks nobody (visual delete cleared outside flag) and puts "alpha".
        same("p after visual p asks nobody", screen.paste("$p", None), [])
        same("p after visual p puts replaced", screen.text(), ["OUT beta gammaalpha"])
        # . after Visual p repeats only the deletion, in nvim 0.12.6 too, so it asks nobody.
        screen.lines("one two")
        screen.outside_changed()
        screen.paste("viwp", ["OUT", None])
        same("visual . asks nobody", screen.paste("w.", None), [])
        same("visual . deletes the next word", screen.text(), ["OUT "])


@case
def plain_p_preserves_line_and_block_types(binary: str, home: Path) -> None:
    with Screen(binary, home) as screen:
        screen.lines("one")
        screen.outside_changed()
        screen.paste("p", ["a\nb\n", None])
        same("linewise outside", screen.text(), ["one", "a", "b"])
        screen.lines("one")
        screen.paste("$p", ["a\nb", None])
        same("charwise outside", screen.text(), ["onea", "b"])
        # Blockwise type from rvim is preserved when outside notice arrives with the same text.
        screen.lines("ab", "cd")
        same("yank block", yanked(screen, "<C-v>jy"), [["clipboard", "a\nc\n", "\x161"]])
        screen.outside_changed()
        screen.paste("$p", ["a\nc\n", None])
        same("blockwise preserved", screen.text(), ["aba", "cdc"])


@case
def scripts_and_explicit_registers_stay_nvim(binary: str, home: Path) -> None:
    with Screen(binary, home) as screen:
        screen.lines("own")
        screen.keys("yy")
        screen.copied()
        screen.outside_changed()
        same('getreg stays own', screen.request("nvim_eval", ['getreg(\'"\')']), "own\n")
        same("normal! p asks nobody", screen.paste(":normal! p<CR>", None), [])
        same("normal! p puts own", screen.text(), ["own", "own"])
        same("feedkeys x asks nobody", screen.paste(":call feedkeys('p', 'x')<CR>", None), [])
        same("feedkeys x puts own", screen.text(), ["own", "own", "own"])
        same('""p asks nobody', screen.paste('""p', None), [])
        same('""p puts own', screen.text(), ["own", "own", "own", "own"])
        same(":put asks nobody", screen.paste(":put<CR>", None), [])
        same(":put puts own", screen.text(), ["own", "own", "own", "own", "own"])
        screen.lines("x")
        same('CTRL-R " asks nobody', screen.paste('a<C-r>"<Esc>', None), [])
        same('CTRL-R " puts own', screen.text(), ["xown", ""])
        screen.lines("x")
        screen.request("nvim_put", [["api"], "c", True, True])
        same("nvim_put puts arg", screen.text(), ["xapi"])
        same("no clipboard_get asked by any script", screen.events("clipboard_get"), [])


@case
def plain_p_two_screens(binary: str, home: Path) -> None:
    socket = home / "s2"
    with Screen(binary, home, "--listen", str(socket)) as one:
        one.lines("first", "second")
        until("the socket", socket.exists)
        with PeerScreen(socket) as two:
            until("two screens", lambda: len(one.request("nvim_list_uis", [])) == 2)
            one.keys("yy")
            one.copied()
            # Screen 1 reports an outside copy; screen 2 does not.
            one.outside_changed()
            same("p on screen 1 asks screen 1", [q[0] for q in one.paste("$p", ["FROM1", None])], ["clipboard"])
            same("screen 1 pasted its clipboard", one.text(), ["firstFROM1", "second"])
            # Screen 2's clipboard did not change: p on screen 2 asks nobody and puts own register.
            same("p on screen 2 asks nobody", two.paste("p", None), [])
            same("screen 2 put own register", one.text(), ["firstFROM1", "first", "second"])
            # dd on screen 2 clears outside flag on ALL screens.
            one.outside_changed()
            two.keys("Gdd")
            same("p on screen 1 after screen 2 dd asks nobody", one.paste("p", None), [])
            same("screen 1 put line deleted by screen 2", one.text(), ["firstFROM1", "first", "second"])
            # With 'clipboard' set, a deletion goes where the key came from, and p asks there.
            one.request("nvim_set_option_value", ["clipboard", "unnamedplus", {}])
            one.copied()
            two.keys("ggdd")
            until("the deletion on screen 2", lambda: two.events("clipboard_set"))
            same("only there", [two.events("clipboard_set"), one.copied()], [[["clipboard", "firstFROM1\n", "V"]], []])
            same("p on screen 2 asks screen 2", [q[0] for q in two.paste("0P", ["FROM2", None])], ["clipboard"])
            same("screen 2 pasted its clipboard", one.text(), ["FROM2first", "second"])


@case
def plain_p_screen_that_does_not_answer_or_empty(binary: str, home: Path) -> None:
    with Screen(binary, home) as screen:
        screen.lines("mine")
        screen.keys("yy")
        screen.copied()
        screen.outside_changed()
        # Silent screen: first plain p falls back to own register after ~200 ms with no warning.
        start = time.monotonic()
        questions = screen.paste("p", None)
        elapsed = time.monotonic() - start
        same("asked once", [q[0] for q in questions], ["clipboard"])
        same("fell back quickly (<1.5s)", elapsed < 1.5, True)
        same("put own register on timeout", screen.text(), ["mine", "mine"])
        same("no warning on plain p timeout", screen.messages().strip(), "")
        # Flag was cleared on timeout: second p does not ask and does not wait 200 ms.
        start = time.monotonic()
        same("second p asks nobody", screen.paste("p", None), [])
        same("second p did not wait", time.monotonic() - start < 0.15, True)
        same("second p put own register", screen.text(), ["mine", "mine", "mine"])
        # Empty clipboard answer also falls back to own register and clears flag.
        screen.lines("mine")
        screen.keys("yy")
        screen.copied()
        screen.outside_changed()
        same("empty asked once", [q[0] for q in screen.paste("p", ["", None])], ["clipboard"])
        same("put own register on empty", screen.text(), ["mine", "mine"])
        same("second p after empty asks nobody", screen.paste("p", None), [])
        same("second p after empty put own", screen.text(), ["mine", "mine", "mine"])


@case
def plain_p_in_local_terminal_and_herdr_late_echo(binary: str, home: Path) -> None:
    clipboard = home / "clipboard"
    clipboard.mkdir(exist_ok=True)
    # 1. Startup with pre-existing clipboard text: plain p puts it.
    (clipboard / "clipboard").write_text("at-start", encoding="utf-8")
    (home / "text").write_text("one\ntwo\n", encoding="utf-8")
    with in_terminal(binary, home, __RVIM_TEST_CLIPBOARD=str(clipboard)) as editor:
        editor.type("$p")
        time.sleep(0.2)
        # 2. dd clears outside; p puts deleted line.
        editor.type("jddp")
        time.sleep(0.15)
        # 3. External copy (>100 ms before key) -> p puts outside text.
        (clipboard / "clipboard").write_text("outside-key\n", encoding="utf-8")
        time.sleep(0.15)
        editor.type("p")
        time.sleep(0.15)
        # 4. dd, external copy, focus gain (\x1b[I]) -> immediate p puts outside text.
        editor.type("dd")
        time.sleep(0.05)
        (clipboard / "clipboard").write_text("outside-focus\n", encoding="utf-8")
        editor.type("\x1b[Ip:wq\r")
        same("the exit", editor.proc.wait(timeout=30), 0)
    same(
        "startup + key + focus gain",
        (home / "text").read_text(encoding="utf-8"),
        "oneat-start\ntwo\noutside-focus\n",
    )

    # 5. Key in the first 50 ms does not block or crash before the startup look runs; after the
    #    100 ms startup look completes, plain p puts the pre-existing clipboard text.
    early_clip = home / "early-clipboard"
    early_clip.mkdir(exist_ok=True)
    (early_clip / "clipboard").write_text("early-clip", encoding="utf-8")
    (home / "text").write_text("ab\n", encoding="utf-8")
    (home / "ready").unlink(missing_ok=True)
    with Terminal(
        binary,
        home,
        "-i",
        "NONE",
        "-n",
        "--cmd",
        "autocmd VimEnter * call writefile([], 'ready')",
        "text",
        __RVIM_TEST_CLIPBOARD=str(early_clip),
    ) as editor:
        # Type within the first 50 ms of launch (before the 100 ms startup timer).
        time.sleep(0.02)
        editor.type("l")
        until("early editor ready", (home / "ready").exists)
        # Wait for the 100 ms startup look to finish and notify the editor, then p.
        time.sleep(0.25)
        editor.type("p:wq\r")
        same("early key exit", editor.proc.wait(timeout=30), 0)
    same(
        "key in first 50ms then p after startup look",
        (home / "text").read_text(encoding="utf-8"),
        "abearly-clip\n",
    )

    # 6. Local herdr pane: two yanks in 100 ms, both written back late, then dd, p puts deleted line;
    #    after the 1 s quiet window rebases, another p still puts deleted, and a later outside copy works.
    herdr_clip = home / "herdr-clipboard"
    herdr_clip.mkdir(exist_ok=True)
    (home / "text").write_text("yank1\nyank2\ndeleted\nkeep\n", encoding="utf-8")
    with in_terminal(binary, home, HERDR_ENV="1", __RVIM_TEST_CLIPBOARD=str(herdr_clip)) as editor:
        editor.type("yy")
        time.sleep(0.04)
        editor.type("jyy")
        until("two osc52 yanks", lambda: len(editor.copied()) >= 2)
        same("both yanks via osc52", editor.copied()[:2], [b"yank1\n", b"yank2\n"])
        editor.type("jdd")
        time.sleep(0.05)
        # Herdr writes both yanks to the machine clipboard late, inside the 1 s quiet window.
        (herdr_clip / "clipboard").write_text("yank1\n", encoding="utf-8")
        time.sleep(0.05)
        (herdr_clip / "clipboard").write_text("yank2\n", encoding="utf-8")
        time.sleep(0.15)
        # Still within 1 s: p puts the deleted line.
        editor.type("p")
        # Wait for the 1 s rebase timer to take the post-echo stamp as the new base.
        time.sleep(1.1)
        editor.type("p")
        time.sleep(0.15)
        # A real external copy after the quiet window MUST be pasted by p.
        (herdr_clip / "clipboard").write_text("from-browser\n", encoding="utf-8")
        time.sleep(0.15)
        editor.type("p:wq\r")
        same("herdr two-yanks exit", editor.proc.wait(timeout=30), 0)
    same(
        "two late yanks ignored, real outside pasted",
        (home / "text").read_text(encoding="utf-8"),
        "yank1\nyank2\nkeep\ndeleted\ndeleted\nfrom-browser\n",
    )

    # 7. Local herdr pane: the same text written back twice by the terminal within 1 s.
    twice_clip = home / "twice-clipboard"
    twice_clip.mkdir(exist_ok=True)
    (home / "text").write_text("same\ndeleted\nkeep\n", encoding="utf-8")
    with in_terminal(binary, home, HERDR_ENV="1", __RVIM_TEST_CLIPBOARD=str(twice_clip)) as editor:
        editor.type("yy")
        until("osc52 same yank", editor.copied)
        editor.type("jdd")
        time.sleep(0.05)
        (twice_clip / "clipboard").write_text("same\n", encoding="utf-8")
        time.sleep(0.05)
        (twice_clip / "clipboard").write_text("same\n", encoding="utf-8")
        time.sleep(1.1)
        editor.type("p:wq\r")
        same("herdr twice exit", editor.proc.wait(timeout=30), 0)
    same(
        "same text written back twice ignored",
        (home / "text").read_text(encoding="utf-8"),
        "same\nkeep\ndeleted\n",
    )


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary")
    parser.add_argument("--only", default="")
    options = parser.parse_args()
    whole_test_deadline(400)
    binary = str(Path(options.binary).resolve())
    failed = 0
    for name, run in CASES.items():
        if options.only not in name:
            continue
        with tempfile.TemporaryDirectory(prefix="clip-", dir="/tmp") as directory:
            try:
                run(binary, Path(directory).resolve())
                print(f"ok   {name}", flush=True)
            except Exception as error:  # noqa: BLE001 - each case is reported
                failed += 1
                print(f"FAIL {name}: {type(error).__name__} {error}", flush=True)
                if not isinstance(error, AssertionError):
                    traceback.print_exc()
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
