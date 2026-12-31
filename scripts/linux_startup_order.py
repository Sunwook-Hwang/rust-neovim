#!/usr/bin/env python3
"""Relink the Linux nvim with its startup-touched functions packed together.

Kernel fault-around maps 64 KB of text around every page fault, so startup code
scattered over the text segment costs RSS far above the bytes it runs. This
script runs the freshly installed binary as a TUI in a pty (the client spawns
an --embed server), records which text pages each process touched with
fault-around set to one page, and relinks with lld and a symbol ordering file:
client-touched functions first, then server-only ones, address order within
each group. One more pass re-measures the ordered binary and regenerates the
order. If the debugfs knob or lld is unavailable the unordered GNU ld binary is
kept; this script never fails the build.

Usage: linux_startup_order.py --build-dir DIR --binary PKG/usr/bin/nvim --runtime DIR
"""
from __future__ import annotations

import argparse
import fcntl
import os
import pty
import select
import shlex
import shutil
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time
from pathlib import Path

PAGE = 4096
KNOB = Path("/sys/kernel/debug/fault_around_bytes")
LINK_OUTPUT = " -o bin/nvim "
FUNCTION_TYPES = set("tTwW")


class Skip(Exception):
    """A reason to keep the unordered binary."""


def text_ranges(maps: str, binary: str) -> list[tuple[int, int]]:
    """Executable mappings of `binary` in a /proc/PID/maps listing."""
    ranges = []
    for line in maps.splitlines():
        fields = line.split()
        if len(fields) >= 6 and fields[1] == "r-xp" and fields[5] == binary:
            start, end = (int(x, 16) for x in fields[0].split("-"))
            ranges.append((start, end))
    return ranges


def present_pages(start: int, entries: bytes) -> set[int]:
    """Addresses of resident pages from the pagemap entries of a range at `start`."""
    return {
        start + i * PAGE
        for i in range(len(entries) // 8)
        if struct.unpack_from("<Q", entries, i * 8)[0] >> 63
    }


def text_symbols(nm_output: str) -> list[tuple[int, int, str]]:
    """(address, size, name) of sized functions from `nm -nS --defined-only`."""
    symbols = []
    for line in nm_output.splitlines():
        fields = line.split()
        if len(fields) == 4 and fields[2] in FUNCTION_TYPES:
            size = int(fields[1], 16)
            if size:
                symbols.append((int(fields[0], 16), size, fields[3]))
    return sorted(symbols)


def startup_order(
    symbols: list[tuple[int, int, str]], client: set[int], server: set[int]
) -> list[str]:
    """Functions on client pages, then on server-only pages, address order in each."""
    order: list[str] = []
    seen: set[str] = set()
    for group in (client, server - client):
        for address, size, name in symbols:
            first = address // PAGE * PAGE
            if name not in seen and any(p in group for p in range(first, address + size, PAGE)):
                seen.add(name)
                order.append(name)
    return order


def lld_link_command(ninja_command: str, output: str, flags: str) -> str:
    """The ninja link command of bin/nvim, writing `output` through lld with `flags`."""
    if ninja_command.count(LINK_OUTPUT) != 1:
        raise Skip(f"link command lacks a single '{LINK_OUTPUT.strip()}'")
    return ninja_command.replace(LINK_OUTPUT, f" -o {shlex.quote(output)} {flags} ")


def _answer_terminal(fd: int, seconds: float, screen: bytearray) -> None:
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        ready, _, _ = select.select([fd], [], [], 0.01)
        if not ready:
            continue
        try:
            data = os.read(fd, 65536)
        except OSError:
            return
        screen += data
        if b"\x1b[6n" in data:
            os.write(fd, b"\x1b[1;1R")
        if b"]11;?" in data:
            os.write(fd, b"\x1b]11;rgb:0000/0000/0000\x1b\\")
        if b"\x1b[c" in data:
            os.write(fd, b"\x1b[?62;22c")


def _resident_text(pid: int, binary: str) -> set[int]:
    maps = Path(f"/proc/{pid}/maps").read_text()
    pages: set[int] = set()
    with open(f"/proc/{pid}/pagemap", "rb") as pagemap:
        for start, end in text_ranges(maps, binary):
            pagemap.seek(start // PAGE * 8)
            pages |= present_pages(start, pagemap.read((end - start) // PAGE * 8))
    return pages


def _children(pid: int) -> list[int]:
    kids = []
    for entry in Path("/proc").iterdir():
        if entry.name.isdigit():
            try:
                stat = (entry / "stat").read_text()
            except OSError:
                continue
            if int(stat.rsplit(")", 1)[1].split()[1]) == pid:
                kids.append(int(entry.name))
    return kids


def touched_pages(binary: str, runtime: str) -> tuple[set[int], set[int]]:
    """Text pages touched by the TUI client and its --embed server(s)."""
    with tempfile.TemporaryDirectory(prefix="startup-order-") as home:
        sample = Path(home, "sample.py")
        sample.write_text("".join(f"value_{i} = {i}\n" for i in range(200)))
        env = {
            "HOME": home, "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
            "TERM": "xterm-256color", "VIMRUNTIME": runtime,
            "LD_LIBRARY_PATH": os.environ.get("LD_LIBRARY_PATH", ""),
            **{f"XDG_{k}_HOME": f"{home}/{k.lower()}" for k in ("CONFIG", "DATA", "STATE", "CACHE")},
        }
        fd, terminal = pty.openpty()
        try:
            editor = subprocess.Popen([binary, "--clean", str(sample)], env=env, stdin=terminal, stdout=terminal,
                                      stderr=terminal, start_new_session=True,
                                      preexec_fn=lambda: fcntl.ioctl(0, termios.TIOCSCTTY, 0))
        except BaseException:
            os.close(fd)
            raise
        finally:
            os.close(terminal)
        servers: list[int] = []
        screen = bytearray()
        try:
            fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 120, 0, 0))
            _answer_terminal(fd, 6, screen)
            for key in b"jjjjkkkkGgg":
                os.write(fd, bytes([key]))
                _answer_terminal(fd, 0.15, screen)
            os.write(fd, b"ihello\x1b")
            _answer_terminal(fd, 0.5, screen)
            client = _resident_text(editor.pid, binary)
            # /proc/PID/exe can name an emulator (Rosetta), so match children by their maps.
            servers = _children(editor.pid)
            server = set().union(*(_resident_text(k, binary) for k in servers))
            if not client or not server:
                raise Skip(f"{binary} did not start a TUI client with an --embed server "
                           f"(client pages {len(client)}, terminal output tail {bytes(screen[-300:])!r})")
        finally:
            editor.kill()
            os.close(fd)
            editor.wait()
            # A server ends when its client is gone; the home directory is deleted after that.
            deadline = time.monotonic() + 10
            while any(Path(f"/proc/{k}/exe").exists() for k in servers) and time.monotonic() < deadline:
                time.sleep(0.05)
    return client, server


def measure(binary: str, runtime: str, order_file: Path, label: str) -> None:
    client, server = touched_pages(binary, runtime)
    nm = subprocess.run(["nm", "-nS", "--defined-only", binary], capture_output=True, text=True, check=True)
    order = startup_order(text_symbols(nm.stdout), client, server)
    order_file.write_text("".join(f"{name}\n" for name in order))
    print(f"linux-startup-order: {label}: client {len(client)} pages, server {len(server)} pages, "
          f"{len(order)} ordered symbols", flush=True)


def fault_around_one_page() -> tuple[Path, str, bool]:
    """Set fault_around_bytes to one page; returns what restore() needs."""
    mounted = False
    if not KNOB.exists():
        subprocess.run(["mount", "-t", "debugfs", "debugfs", str(KNOB.parent)], capture_output=True)
        mounted = KNOB.exists()
    try:
        old = KNOB.read_text().strip()
        KNOB.write_text(str(PAGE))
    except OSError as error:
        if mounted:
            subprocess.run(["umount", str(KNOB.parent)], capture_output=True)
        raise Skip(f"{KNOB} is not writable ({error}); run the build container with --privileged")
    return KNOB, old, mounted


def restore(knob: Path, old: str, mounted: bool) -> None:
    knob.write_text(old)
    if mounted:
        subprocess.run(["umount", str(knob.parent)], capture_output=True)


def relink(build_dir: str, binary: str, runtime: str) -> None:
    lld_dir = Path(subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip(),
                   "lib/rustlib/x86_64-unknown-linux-gnu/bin/gcc-ld")
    if not (lld_dir / "ld.lld").exists():
        raise Skip(f"no rust-lld wrapper at {lld_dir}")
    ninja = subprocess.check_output(["ninja", "-C", build_dir, "-t", "commands", "bin/nvim"], text=True)
    command = ninja.strip().splitlines()[-1]
    with tempfile.TemporaryDirectory(prefix="startup-order-", dir=Path(binary).parent.parent) as work:
        order = Path(work, "order.txt")
        measure(binary, runtime, order, "pass 0 (GNU ld)")
        for label in ("pass 1", "final"):
            output = str(Path(work, "nvim"))
            flags = (f"-B{shlex.quote(str(lld_dir))} -fuse-ld=lld "
                     f"-Wl,--symbol-ordering-file={shlex.quote(str(order))} -Wl,--no-warn-symbol-ordering")
            subprocess.run(lld_link_command(command, output, flags), shell=True, cwd=build_dir, check=True)
            measure(output, runtime, order, f"{label} (lld ordered)")
            if label == "final":
                shutil.copymode(binary, output)
                os.replace(output, binary)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--build-dir", required=True)
    parser.add_argument("--binary", required=True)
    parser.add_argument("--runtime", required=True)
    args = parser.parse_args()
    binary = os.path.realpath(args.binary)
    started = time.monotonic()
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    try:
        knob = fault_around_one_page()
        try:
            relink(args.build_dir, binary, args.runtime)
        finally:
            restore(*knob)
    except Exception as error:  # an ordering failure must never fail the package build
        print(f"linux-startup-order: WARNING: {error}; keeping the unordered GNU ld binary", file=sys.stderr)
        return 0
    print(f"linux-startup-order: relinked {binary} in {time.monotonic() - started:.0f} s")
    return 0


if __name__ == "__main__":
    sys.exit(main())
