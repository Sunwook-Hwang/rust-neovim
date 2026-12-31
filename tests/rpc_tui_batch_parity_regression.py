#!/usr/bin/env python3
"""Parity & large-redraw regression test for RS-114 (64 KiB RPC/rstream) and RS-115 (TUI ASCII runs).

Verifies that a 60x200 full-screen PTY redraw containing:
1. Dense 200-column ASCII lines with multiple highlight attributes (tests RS-115 run batching).
2. Double-width CJK & multibyte UTF-8 characters mixed with ASCII (tests RS-115 fallback boundary).
3. A jump to a second page and a `:help` split, together > 32 KiB of msgpack redraw data (tests
   RS-114 64 KiB server packer & client rstream buffers).
exits cleanly and emits every expected line into the PTY stream.

The `:help` split draws the second page again, lower on the screen. So the marker of that page must
reach the terminal *before* the help text, or the redraw of the page itself was lost. The marker line
starts with a different byte than the line it replaces: the editor only sends the cells that changed.
"""

from __future__ import annotations

import fcntl
import os
import pty
import select
import shutil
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


def run_in_pty(
    cmd: list[str], env: dict[str, str], rows: int = 60, cols: int = 200, timeout: float = 15.0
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
        deadline = time.monotonic() + timeout
        while True:
            rem = deadline - time.monotonic()
            if rem <= 0:
                proc.kill()
                proc.wait(timeout=5)
                raise TimeoutError(f"PTY command timed out: {cmd}")
            r, _, _ = select.select([master], [], [], min(0.1, rem))
            if r:
                try:
                    chunk = os.read(master, 65536)
                    if not chunk:
                        break
                    out.extend(chunk)
                except OSError:
                    break
            if proc.poll() is not None:
                while True:
                    r2, _, _ = select.select([master], [], [], 0.02)
                    if not r2:
                        break
                    try:
                        chunk = os.read(master, 65536)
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


PAGE2_LINE = "PAGE2_RS114_MARKER_" + ("0123456789" * 17)
HELP_TEXT = b"Nvim documentation"


def make_help(base: Path) -> Path:
    """A runtime directory with help.txt and its tag: doc/tags is build output a source tree lacks."""
    doc = base / "help/doc"
    doc.mkdir(parents=True)
    shutil.copy(ROOT / "runtime/doc/help.txt", doc / "help.txt")
    (doc / "tags").write_text("help.txt\thelp.txt\t/*help.txt*\n", encoding="utf-8")
    return doc.parent


def editor_args(binary: str, help_rtp: Path, sample: Path) -> list[str]:
    return [
        binary,
        "--clean",
        "-n",
        "--cmd",
        f"set runtimepath^={help_rtp}",
        # The help ftplugin needs the vimdoc parser, which a plain cargo build does not have.
        "--cmd",
        "lua vim.treesitter.start = function() end",
        str(sample),
        "-c",
        "redraw",
        "-c",
        "call cursor(121, 1) | normal! zt",
        "-c",
        "redraw",
        "-c",
        "help",
        "-c",
        "redraw",
        "+qa!",
    ]


def check_stream(name: str, rc: int, out: bytes) -> None:
    assert rc == 0, f"{name}: wide PTY redraw failed with rc={rc}"
    assert b"RS115_ASCII_RUN_HEAD_" in out, f"{name}: missing ASCII run line in PTY output"
    assert "RS115_MIXED_한글_漢字_END_".encode("utf-8") in out, (
        f"{name}: missing multibyte/CJK line in PTY output"
    )
    help_at = out.find(HELP_TEXT)
    assert help_at >= 0, f"{name}: missing :help buffer in PTY output"
    # The whole line, unbroken: one ASCII run.
    page2_at = out.find(PAGE2_LINE.encode())
    assert page2_at >= 0, f"{name}: missing page-2 marker in PTY output"
    assert page2_at < help_at, f"{name}: page 2 was only drawn by the :help split"


def main() -> int:
    binary = resolve_binary(sys.argv)

    with tempfile.TemporaryDirectory(prefix="rvi-rs114-115-") as tmp:
        base = Path(tmp).resolve()
        runtime = merged_runtime(base)
        for sub in ("cache", "cfg", "data", "state"):
            (base / sub).mkdir(parents=True, exist_ok=True)

        sample = base / "wide.txt"
        lines = []
        for i in range(180):
            if i == 0:
                lines.append("RS115_ASCII_RUN_HEAD_" + ("abcdef0123456789" * 11))
            elif i == 1:
                lines.append("RS115_MIXED_한글_漢字_END_" + ("xyz" * 40))
            elif i == 120:
                lines.append(PAGE2_LINE)
            else:
                lines.append(f"line_{i:04d}_" + ("qwertyuiopasdfghjklzxcvbnm" * 7))
        sample.write_text("\n".join(lines) + "\n", encoding="utf-8")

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

        help_rtp = make_help(base)
        rc, out = run_in_pty(editor_args(str(binary), help_rtp, sample), env)
        check_stream("rvi", rc, out)

        # Parity check against official `nvim` on PATH (never silently skip).
        official = oracle_path()
        assert official is not None, "SKIP: official nvim not found on PATH"
        off_env = {k: v for k, v in env.items() if k not in ("VIMRUNTIME", "NVIM_APPNAME")}
        rc_off, out_off = run_in_pty(editor_args(official, help_rtp, sample), off_env)
        check_stream("nvim", rc_off, out_off)
        assert len(out) <= int(len(out_off) * 1.15) + 512, (
            f"rvi PTY output unexpectedly larger than official nvim: rvi={len(out)} vs nvim={len(out_off)}"
        )

    print(f"rpc_tui_batch_parity_regression: ok (rvi_pty_bytes={len(out)}, nvim_pty_bytes={len(out_off)})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
