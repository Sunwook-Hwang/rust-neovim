#!/usr/bin/env python3
# mode: positional-binary (binary under test is argv[1])
"""A command line in a terminal gives the output, the exit code and the editor of nvim 0.12.6 (#946).

In a terminal rvim starts its server before it has applied the command line. It did so for wrong command lines,
too: then both processes printed the error, mixed byte by byte. Each option is given alone, twice, with a file,
without its argument, with `=`, in clusters, behind `--` and together with an error. Without a screen the output
has to be that of nvim to the byte, with a screen the state of the editor; no process may be left.

usage: command_line_errors_in_terminal_parity.py <binary> [all]
"""

import contextlib
import fcntl
import json
import os
import pty
import re
import select
import struct
import subprocess
import sys
import tempfile
import termios
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

# What the editor became, and its end. `:q` would ask about other files.
REPORT = """
function! Report() abort
  let g:state = [mode(1), &readonly, &binary, &modifiable, &write, &arabic, &rightleft, &diff, &verbose, &window,
    \\ &loadplugins, &shadafile, &updatecount, winnr('$'), tabpagenr('$'), argv(), bufname('%'), v:swapcommand,
    \\ v:errmsg, exists('g:x'), &swapfile, getline(1, '$')]
  call writefile([json_encode(g:state)], $OUT)
  qall!
endfunction
autocmd VimEnter * ++nested call Report()
"""
VALUES = {
    "-c": "let g:x = 1", "--cmd": "let g:x = 1", "-S": "s.vim", "-s": "keys", "-u": "my.vim", "-i": "NONE",
    "-w": "out", "-W": "out", "-t": "tag", "-q": "errors", "-U": "x", "--listen": "./sock",
    "--server": "./none", "--startuptime": "times", "-l": "a.lua",
}  # fmt: skip
FLAGS = """-A -b -d -e -E -f -H -L -m -M -n -N -o -o3 -O2 -p -p2 -r -R -V1 -X -Z --clean --noplugin --literal
--luamod-dev --headless -es -Es --help -h -? -v --version --api-info --none --HELP --help=x --headless=x --embedded -nR
-nRo2 -nZ -Rq -bt -w5 -cqa! -tx -qx -qerrors - -- + --remote-ui -version""".split()
# These end without a word from the configuration.
NEED_QUIT = {"--clean", "--headless=x", "-es", "-Es", "-l"}
OTHER_TEXT = {"-v", "--version", "--api-info", "-version"}


def cases(is_complete):
    for option, value in VALUES.items():
        yield [option]
        yield [option + "=" + value]
        yield [option + value]
        yield [option, value]
        yield [option, value, "f1"]
        yield [option, value, option, value]
        yield ["-nR" + option[1:], value]
        yield ["f1", option]
    for flag in FLAGS:
        yield [flag]
        yield [flag, "--cmd=x"]
        if not is_complete:
            continue
        yield [flag, flag]
        yield [flag, "f1", "f2"]
        yield ["f1", flag]
        yield ["--", flag]
        yield [flag, "-w", "a", "-w", "b"]
    for count in (10, 11):
        yield ["-c", "echo 1"] * count
        yield ["--cmd", "let g:x = 1"] * count
        yield ["+let g:x = 1"] * count
    yield ["-s", "keys", "-s", "keys"]
    yield ["-w", "a", "-W", "b"]
    yield ["--embed", "-es"]
    yield ["-es", "--embed"]
    yield ["-t", "tag", "-q", "errors"]
    yield ["-S", "-n"]
    yield []


def run(binary, args):
    with tempfile.TemporaryDirectory(prefix="cmdline-") as home:
        home = os.path.realpath(home)
        work = Path(home) / "work"
        work.mkdir()
        env = editor_env(binary, home, OUT=f"{home}/state", TERM="xterm-256color")
        config = Path(home) / ".config/nvim"
        config.mkdir(parents=True, exist_ok=True)
        (config / "init.vim").write_text(REPORT)
        (work / "my.vim").write_text(REPORT)
        for name, text in {"s.vim": "let g:x = 2\n", "keys": "", "errors": "f1:1:2: wrong\n", "f1": "a\n", "f2": "b\n",
                           "a.lua": "print('script')\n", "tags": "tag\tf1\t1\n"}.items():  # fmt: skip
            (work / name).write_text(text)
        if NEED_QUIT & set(args) or "--headless" in args and "--clean" in args:
            args = ["+qa!", *args]
        master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
        alive, held = os.pipe()  # every process of the editor holds the end that is written to
        done = subprocess.Popen(
            [binary, *args], cwd=work, env=env, stdin=slave, stdout=slave, stderr=slave, pass_fds=(held,),
            start_new_session=True,
        )  # fmt: skip
        os.close(held)  # macOS drops what was not yet read when nobody has the terminal: `slave` stays open
        out, start, ended = b"", time.monotonic(), None
        enters = start + 2
        while time.monotonic() - start < 30:
            ready = select.select([master, alive], [], [], 0.05)[0]
            if master in ready:
                out += os.read(master, 65536)
            if time.monotonic() > enters:  # a file without a swap file cannot be recovered: "Press ENTER"
                enters += 1
                with contextlib.suppress(OSError):  # the editor has just ended
                    os.write(master, b"\r")
            if ended is None and done.poll() is not None:
                ended = time.monotonic()
            if alive in ready and master not in ready and ended is not None:
                break
            if ended is not None and time.monotonic() - ended > 10:
                break
        left = "" if select.select([alive], [], [], 0)[0] else "a process is left"
        if ended is None:
            done.kill()
            left = "no end"
        code = done.wait()
        os.close(alive)
        while select.select([master], [], [], 0)[0]:
            out += os.read(master, 65536)
        os.close(slave)
        os.close(master)
        state = Path(home) / "state"
        state = json.loads(state.read_text()) if state.exists() else None
    has_screen = b"\x1b[?1049h" in out
    text = "a screen" if has_screen else out.replace(home.encode(), b"HOME").replace(b"\r\n", b"\n").decode(errors="replace")
    if OTHER_TEXT & set(args) and not has_screen and code == 0:
        text = f"{text.count('NVIM v')} versions"
    name = re.escape(Path(binary).name)
    text = re.sub(rf'^{name}(?=: )|(?<=with "){name}(?= -h)', "NAME", text, flags=re.M)
    text = re.sub(r"(?<=\AUsage:\n  )[nr]vim(?= \[options])", "NAME", text)
    return {"code": code, "text": text, "state": state, "left": left}


def main():
    binary, nvim = os.path.abspath(sys.argv[1]), str(pinned_nvim())
    lines = list(cases(is_complete=sys.argv[2:] == ["all"]))
    wrong = 0
    with ThreadPoolExecutor(3) as pool:
        nvims = pool.map(lambda args: run(nvim, args), lines)
        rvims = pool.map(lambda args: run(binary, args), lines)
        for args, want, have in zip(lines, nvims, rvims):
            if want != have:
                wrong += 1
                print(args)
                for key in want:
                    if want[key] != have[key]:
                        print(f"   {key}: nvim {str(want[key])[:400]!r}\n   {key}: rvim {str(have[key])[:400]!r}")
    if wrong:
        sys.exit(f"FAIL: {wrong} of {len(lines)} command lines differ from nvim")
    print(f"PASS: {len(lines)} command lines in a terminal are as in nvim")


if __name__ == "__main__":
    main()
