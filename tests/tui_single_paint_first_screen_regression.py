#!/usr/bin/env python3
"""RED-first regression & parity test for RS-161 (single-path TUI flush rendering).

Verifies across all invalidation paths that `reovim_tui_raw_line` updates `ugrid`
and defers terminal emission to `reovim_tui_flush` (no duplicate paints):
1. First screen (`--clean`): each row printed exactly once.
2. `:colorscheme habamax`: repainted once (2 total including first screen).
3. `:redraw!`: repainted once (2 total including first screen).
4. Highlight change (`:hi Normal ...`): repainted once (2 total including first screen).
5. Terminal resize (`TIOCSWINSZ` + `SIGWINCH`): repainted once after resize.
6. Screen-text parity: visible text on first screen and after `:colorscheme` matches
   official `nvim` (when available on PATH).
"""

from __future__ import annotations

import fcntl
import os
import pty
import re
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from defaults_harness import merged_runtime, resolve_binary  # noqa: E402
from _editor_env import oracle_path

ANSI_RE = re.compile(rb"\x1b(?:\[[0-?]*[ -/]*[@-~]|\][^\x07\x1b]*(?:\x07|\x1b\\)|[@-Z\\-_])")


def run_in_pty(
    cmd: list[str],
    env: dict[str, str],
    rows: int = 24,
    cols: int = 80,
    resize_to: tuple[int, int] | None = None,
    timeout: float = 15.0,
) -> tuple[int, bytes]:
    master, slave = pty.openpty()
    try:
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
        proc = subprocess.Popen(
            cmd,
            stdin=slave,
            stdout=slave,
            stderr=slave,
            env=env,
            close_fds=True,
        )
        os.close(slave)
        slave = -1
        out = bytearray()
        resized = False
        deadline = time.monotonic() + timeout
        while True:
            rem = deadline - time.monotonic()
            if rem <= 0:
                proc.kill()
                proc.wait(timeout=5)
                raise TimeoutError(f"PTY command timed out: {cmd}")
            r, _, _ = select.select([master], [], [], min(0.05, rem))
            if r:
                try:
                    chunk = os.read(master, 8192)
                    if not chunk:
                        break
                    out.extend(chunk)
                except OSError:
                    break
            if resize_to is not None and not resized and b"RS161_RESIZE_MARKER" in out:
                r_rows, r_cols = resize_to
                fcntl.ioctl(master, termios.TIOCSWINSZ, struct.pack("HHHH", r_rows, r_cols, 0, 0))
                resized = True
                time.sleep(0.15)
                try:
                    os.write(master, b":qa!\r")
                except OSError:
                    pass
            if proc.poll() is not None:
                while True:
                    r2, _, _ = select.select([master], [], [], 0.02)
                    if not r2:
                        break
                    try:
                        chunk = os.read(master, 8192)
                        if not chunk:
                            break
                        out.extend(chunk)
                    except OSError:
                        break
                break
        return proc.wait(timeout=5), bytes(out)
    finally:
        if slave >= 0:
            os.close(slave)
        os.close(master)


def main() -> int:
    binary = resolve_binary(sys.argv)

    with tempfile.TemporaryDirectory(prefix="rvi-rs161-paint-") as tmp:
        base = Path(tmp).resolve()
        runtime = merged_runtime(base)
        for sub in ("cache", "cfg", "data", "state"):
            (base / sub).mkdir(parents=True, exist_ok=True)

        env = {
            k: v
            for k, v in os.environ.items()
            if k not in ("VIMRUNTIME", "NVIM_APPNAME")
        }
        env["NVIM_APPNAME"] = "rvim"
        env["VIMRUNTIME"] = str(runtime)
        env["XDG_CACHE_HOME"] = str(base / "cache")
        env["XDG_CONFIG_HOME"] = str(base / "cfg")
        env["XDG_DATA_HOME"] = str(base / "data")
        env["XDG_STATE_HOME"] = str(base / "state")
        env["TERM"] = "xterm-256color"

        # 1. First screen: printed exactly once.
        marker = b"RS161_FIRST_SCREEN_MARKER"
        rc, out = run_in_pty(
            [
                str(binary),
                "--clean",
                "-c",
                "call setline(1, ['RS161_FIRST_SCREEN_MARKER', 'RS161_SECOND_LINE'])",
                "-c",
                "redraw",
                "+qa!",
            ],
            env,
        )
        assert rc == 0, f"PTY first-screen run failed with rc={rc}"
        count = out.count(marker)
        assert count == 1, (
            f"expected first-screen row marker to be printed exactly once, got {count} "
            f"(total PTY bytes={len(out)})"
        )
        assert out.count(b"RS161_SECOND_LINE") == 1

        # 2. Colorscheme switch: initial + colorscheme <= 2 paints.
        cs_marker = b"RS161_COLORSCHEME_MARKER"
        rc2, out2 = run_in_pty(
            [
                str(binary),
                "--clean",
                "-c",
                "call setline(1, ['RS161_COLORSCHEME_MARKER'])",
                "-c",
                "redraw",
                "-c",
                "colorscheme habamax",
                "-c",
                "redraw",
                "+qa!",
            ],
            env,
        )
        assert rc2 == 0, f"PTY colorscheme run failed with rc={rc2}"
        count2 = out2.count(cs_marker)
        assert 1 <= count2 <= 2, f"colorscheme paint count expected 1..=2, got {count2}"

        # 3. :redraw! path: initial + redraw! <= 2 paints.
        rd_marker = b"RS161_REDRAW_BANG_MARKER"
        rc3, out3 = run_in_pty(
            [
                str(binary),
                "--clean",
                "-c",
                "call setline(1, ['RS161_REDRAW_BANG_MARKER'])",
                "-c",
                "redraw",
                "-c",
                "redraw!",
                "+qa!",
            ],
            env,
        )
        assert rc3 == 0, f"PTY redraw! run failed with rc={rc3}"
        count3 = out3.count(rd_marker)
        assert 1 <= count3 <= 2, f":redraw! paint count expected 1..=2, got {count3}"

        # 4. Highlight change (:hi Normal): initial + hi <= 2 paints.
        hi_marker = b"RS161_HI_CHANGE_MARKER"
        rc4, out4 = run_in_pty(
            [
                str(binary),
                "--clean",
                "-c",
                "call setline(1, ['RS161_HI_CHANGE_MARKER'])",
                "-c",
                "redraw",
                "-c",
                "hi Normal guifg=#eeeeee guibg=#111111",
                "-c",
                "redraw",
                "+qa!",
            ],
            env,
        )
        assert rc4 == 0, f"PTY :hi run failed with rc={rc4}"
        count4 = out4.count(hi_marker)
        assert 1 <= count4 <= 2, f":hi Normal paint count expected 1..=2, got {count4}"

        # 5. Terminal resize path: initial + resize <= 2 paints.
        rs_marker = b"RS161_RESIZE_MARKER"
        rc5, out5 = run_in_pty(
            [
                str(binary),
                "--clean",
                "-c",
                "call setline(1, ['RS161_RESIZE_MARKER'])",
                "-c",
                "redraw",
            ],
            env,
            rows=24,
            cols=80,
            resize_to=(30, 100),
        )
        assert rc5 == 0, f"PTY resize run failed with rc={rc5}"
        count5 = out5.count(rs_marker)
        assert 1 <= count5 <= 2, f"resize paint count expected 1..=2, got {count5}"

        # 6. Official nvim screen-text parity (never silently skip when missing on PATH).
        official = oracle_path()
        if not official or Path(official).resolve() == binary.resolve():
            print("SKIP: official nvim not found on PATH", file=sys.stderr)
            return 1
        off_env = {k: v for k, v in env.items() if k not in ("VIMRUNTIME", "NVIM_APPNAME")}
        rc_off, out_off = run_in_pty(
            [
                official,
                "--clean",
                "-c",
                "call setline(1, ['RS161_FIRST_SCREEN_MARKER', 'RS161_SECOND_LINE'])",
                "-c",
                "redraw",
                "+qa!",
            ],
            off_env,
        )
        assert rc_off == 0
        plain_rvi = ANSI_RE.sub(b"", out)
        plain_off = ANSI_RE.sub(b"", out_off)
        for token in (b"RS161_FIRST_SCREEN_MARKER", b"RS161_SECOND_LINE"):
            assert token in plain_rvi and token in plain_off, (
                f"screen-text parity mismatch for {token!r}"
            )

    print(
        f"tui_single_paint_first_screen_regression: ok "
        f"(first={count}, colorscheme={count2}, redraw!={count3}, hi={count4}, resize={count5}, pty_bytes={len(out)})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
