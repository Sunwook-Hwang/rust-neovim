#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""The `_defaults` TTY probes (OSC 11 'background', DECRQSS/XTGETTCAP 'termguicolors') and the
progress autocmd, rvim vs official Neovim.

Runs the real TUI in a pseudo-terminal with an empty init.lua. The test plays the host
terminal: it answers the OSC 11 + DSR and DECRQSS queries the editor sends at startup, then
reads back 'background', 'termguicolors' and the `nvim.tty` / `nvim.progress` autocmds.
"""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import json
import os
import select
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import binaries, isolated_env, report  # noqa: E402
from _pty_process import PtyProcess  # noqa: E402

ESC = b"\x1b"
OSC11_QUERY = ESC + b"]11;?\x07"
DSR_QUERY = ESC + b"[5n"
DECRQSS_QUERY = ESC + b"P$qm" + ESC + b"\\"
XTGETTCAP_PREFIX = ESC + b"P+q"



def answers(bg_reply: bytes | None, truecolor: bool) -> list[tuple[bytes, bytes]]:
    """Terminal replies keyed by the query that triggers them."""
    out: list[tuple[bytes, bytes]] = []
    if bg_reply is not None:
        out.append((OSC11_QUERY, ESC + b"]11;" + bg_reply + b"\x07"))
    out.append((DSR_QUERY, ESC + b"[0n"))
    if truecolor:
        out.append((DECRQSS_QUERY, ESC + b"P1$r48:2:1:2:3m" + ESC + b"\\"))
    return out


def run_tui(
    binary: Path,
    root: Path,
    mode: str,
    *,
    bg_reply: bytes | None,
    truecolor: bool,
    extra_args: list[str],
    tag: str,
    expected: tuple[str, int],
) -> dict:
    """The state once 'background' and 'termguicolors' are as `expected`, or after a minute."""
    sub = root / f"{mode}_{tag}"
    sub.mkdir()
    out_json = sub / "state.json"
    init = sub / "init.lua"
    init.write_text("-- empty user config\n", encoding="utf-8")
    env = isolated_env(sub / "xdg", {"HOME": str(sub), "TERM": "xterm-256color", "COLORTERM": "", "LC_ALL": "C"})
    argv = [str(binary), "-u", str(init), "-i", "NONE", "-n", *extra_args]
    with PtyProcess(argv, env, cwd=sub) as editor:
        buf = converse(editor, bg_reply, truecolor, out_json, expected)
    assert out_json.is_file(), f"{mode}/{tag}: no state written; tail={buf[-400:]!r}"
    state = json.loads(out_json.read_text(encoding="utf-8"))
    state["tty"] = sorted(state["tty"])
    return state


def converse(editor: PtyProcess, bg_reply: bytes | None, truecolor: bool, out_json: Path, expected: tuple[str, int]) -> bytes:
    """Play the terminal until the state is `expected`, quit the editor and return what it printed."""
    fd = editor.fd
    pending = answers(bg_reply, truecolor)
    answered: dict[bytes, int] = {}
    buf = b""
    next_probe = time.time() + 2.5  # long enough for a wrong answer to show
    waiting = False
    deadline = time.time() + 60
    probe_cmd = (
        ":call writefile([json_encode({"
        "'bg': &background, 'tgc': &termguicolors,"
        "'tty': exists('#nvim.tty') ? map(nvim_get_autocmds({'group': 'nvim.tty'}), 'v:val.event') : [],"
        "'progress': exists('#nvim.progress') ? map(nvim_get_autocmds({'group': 'nvim.progress'}), 'v:val.event') : [],"
        f"}})], '{out_json}.part') | call rename('{out_json}.part', '{out_json}')\r"
    )
    while time.time() < deadline:
        if select.select([fd], [], [], 0.05)[0]:
            try:
                chunk = os.read(fd, 65536)
            except OSError:
                break
            if not chunk:
                break
            buf += chunk
            # Answer every occurrence: the TUI sends its own OSC 11/DSR queries as well.
            for query, reply in pending:
                count = buf.count(query)
                while answered.get(query, 0) < count:
                    os.write(fd, reply)
                    answered[query] = answered.get(query, 0) + 1
        if waiting and out_json.is_file():
            waiting = False
            state = json.loads(out_json.read_text(encoding="utf-8"))
            if (state["bg"], state["tgc"]) == expected:
                break
        if not waiting and time.time() >= next_probe:
            out_json.unlink(missing_ok=True)
            os.write(fd, b"\x1b" + probe_cmd.encode())
            waiting = True
            next_probe = time.time() + 0.5
    try:
        os.write(fd, b":qa!\r")
    except OSError:
        pass
    end = time.time() + 30
    while time.time() < end:
        if editor.proc.poll() is not None:
            break
        if select.select([fd], [], [], 0.05)[0]:
            try:
                os.read(fd, 65536)
            except OSError:
                pass
    return buf


SCENARIOS = [
    # tag, bg reply, DECRQSS truecolor reply, extra argv, expected bg, expected tgc
    ("light", b"rgb:ffff/ffff/ffff", True, [], "light", 1),
    ("dark", b"rgba:1/2/3/f", False, [], "dark", 0),
    ("user_set", b"rgb:ffff/ffff/ffff", True, ["-c", "set background=dark notermguicolors"], "dark", 0),
]


def main() -> int:
    name = Path(__file__).stem
    rvim, nvim = binaries(name)
    got, ref, bad = {}, {}, []
    with tempfile.TemporaryDirectory(prefix="defaults-tty-") as td:
        root = Path(td).resolve()
        for tag, bg, truecolor, extra, want_bg, want_tgc in SCENARIOS:
            got[tag] = run_tui(rvim, root, "rvim", bg_reply=bg, truecolor=truecolor, extra_args=extra, tag=tag,
                               expected=(want_bg, want_tgc))
            ref[tag] = run_tui(nvim, root, "nvim", bg_reply=bg, truecolor=truecolor, extra_args=extra, tag=tag,
                               expected=(want_bg, want_tgc))
            if (got[tag]["bg"], got[tag]["tgc"]) != (want_bg, want_tgc):
                bad.append(f"rvim {tag}: expected bg={want_bg} tgc={want_tgc}, got {got[tag]}")
    return report(name, got, ref, extra_failures=bad)


if __name__ == "__main__":
    raise SystemExit(main())
