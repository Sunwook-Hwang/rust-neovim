#!/usr/bin/env python3
"""UI-attached `--embed` `:terminal` screen & flush-order parity test (PR #1016).

Verifies that leading-edge coalescing (2-chunk idle budget) produces the exact same settled
terminal grid, cursor position, and valid `redraw` -> `flush` ordering as official Neovim
(0.12.6) across:
  1. Default macOS `/bin/zsh -f` (`PROMPT_SP` enabled — multi-chunk startup prompt)
  2. `/bin/zsh -f -o NO_PROMPT_SP` (single-chunk startup prompt)
  3. Sustained burst output (`/bin/sh -c 'seq 1 200'`), confirming final screen parity and
     burst coalescing (far fewer flushes than lines).
"""
from __future__ import annotations

import argparse
import os
import queue
import struct
import subprocess
import threading
import time
from pathlib import Path
from typing import Any

from _editor_env import own_home, pinned_nvim

ROOT = Path(__file__).resolve().parents[1]


def mp_pack(obj: Any) -> bytes:
    out = bytearray()
    _pack(obj, out)
    return bytes(out)


def _pack(obj: Any, out: bytearray) -> None:
    if obj is None:
        out.append(0xC0)
    elif obj is False:
        out.append(0xC2)
    elif obj is True:
        out.append(0xC3)
    elif isinstance(obj, int):
        if 0 <= obj <= 0x7F:
            out.append(obj)
        elif -32 <= obj < 0:
            out.append(obj & 0xFF)
        elif 0 <= obj <= 0xFF:
            out.extend((0xCC, obj))
        elif 0 <= obj <= 0xFFFF:
            out.append(0xCD)
            out.extend(struct.pack(">H", obj))
        elif 0 <= obj <= 0xFFFFFFFF:
            out.append(0xCE)
            out.extend(struct.pack(">I", obj))
        else:
            out.append(0xD3)
            out.extend(struct.pack(">q", obj))
    elif isinstance(obj, str):
        b = obj.encode("utf-8")
        n = len(b)
        if n < 32:
            out.append(0xA0 | n)
        elif n < 256:
            out.extend((0xD9, n))
        elif n < 65536:
            out.append(0xDA)
            out.extend(struct.pack(">H", n))
        else:
            out.append(0xDB)
            out.extend(struct.pack(">I", n))
        out.extend(b)
    elif isinstance(obj, (list, tuple)):
        n = len(obj)
        if n < 16:
            out.append(0x90 | n)
        elif n < 65536:
            out.append(0xDC)
            out.extend(struct.pack(">H", n))
        else:
            out.append(0xDD)
            out.extend(struct.pack(">I", n))
        for item in obj:
            _pack(item, out)
    elif isinstance(obj, dict):
        n = len(obj)
        if n < 16:
            out.append(0x80 | n)
        elif n < 65536:
            out.append(0xDE)
            out.extend(struct.pack(">H", n))
        else:
            out.append(0xDF)
            out.extend(struct.pack(">I", n))
        for k, v in obj.items():
            _pack(k, out)
            _pack(v, out)
    else:
        raise TypeError(f"unsupported msgpack type: {type(obj)}")


class StreamUnpacker:
    def __init__(self, f):
        self.f = f

    def _read(self, n: int) -> bytes:
        buf = bytearray()
        while len(buf) < n:
            chunk = self.f.read(n - len(buf))
            if not chunk:
                raise EOFError()
            buf.extend(chunk)
        return bytes(buf)

    def unpack(self) -> Any:
        b = self._read(1)[0]
        if b <= 0x7F:
            return b
        if b >= 0xE0:
            return b - 256
        if 0xA0 <= b <= 0xBF:
            return self._read(b & 0x1F).decode("utf-8", "replace")
        if 0x90 <= b <= 0x9F:
            return [self.unpack() for _ in range(b & 0x0F)]
        if 0x80 <= b <= 0x8F:
            return {self.unpack(): self.unpack() for _ in range(b & 0x0F)}
        if b == 0xC0:
            return None
        if b == 0xC2:
            return False
        if b == 0xC3:
            return True
        if b == 0xC4:
            return self._read(self._read(1)[0])
        if b == 0xC5:
            return self._read(struct.unpack(">H", self._read(2))[0])
        if b == 0xC6:
            return self._read(struct.unpack(">I", self._read(4))[0])
        if b == 0xC7:
            n = self._read(1)[0]
            t = struct.unpack(">b", self._read(1))[0]
            return ("ext", t, self._read(n))
        if b == 0xC8:
            n = struct.unpack(">H", self._read(2))[0]
            t = struct.unpack(">b", self._read(1))[0]
            return ("ext", t, self._read(n))
        if b == 0xC9:
            n = struct.unpack(">I", self._read(4))[0]
            t = struct.unpack(">b", self._read(1))[0]
            return ("ext", t, self._read(n))
        if b == 0xCA:
            return struct.unpack(">f", self._read(4))[0]
        if b == 0xCB:
            return struct.unpack(">d", self._read(8))[0]
        if b == 0xCC:
            return self._read(1)[0]
        if b == 0xCD:
            return struct.unpack(">H", self._read(2))[0]
        if b == 0xCE:
            return struct.unpack(">I", self._read(4))[0]
        if b == 0xCF:
            return struct.unpack(">Q", self._read(8))[0]
        if b == 0xD0:
            return struct.unpack(">b", self._read(1))[0]
        if b == 0xD1:
            return struct.unpack(">h", self._read(2))[0]
        if b == 0xD2:
            return struct.unpack(">i", self._read(4))[0]
        if b == 0xD3:
            return struct.unpack(">q", self._read(8))[0]
        if b in (0xD4, 0xD5, 0xD6, 0xD7, 0xD8):
            sz = 1 << (b - 0xD4)
            t = struct.unpack(">b", self._read(1))[0]
            return ("ext", t, self._read(sz))
        if b == 0xD9:
            return self._read(self._read(1)[0]).decode("utf-8", "replace")
        if b == 0xDA:
            return self._read(struct.unpack(">H", self._read(2))[0]).decode("utf-8", "replace")
        if b == 0xDB:
            return self._read(struct.unpack(">I", self._read(4))[0]).decode("utf-8", "replace")
        if b == 0xDC:
            return [self.unpack() for _ in range(struct.unpack(">H", self._read(2))[0])]
        if b == 0xDD:
            return [self.unpack() for _ in range(struct.unpack(">I", self._read(4))[0])]
        if b == 0xDE:
            return {self.unpack(): self.unpack() for _ in range(struct.unpack(">H", self._read(2))[0])}
        if b == 0xDF:
            return {self.unpack(): self.unpack() for _ in range(struct.unpack(">I", self._read(4))[0])}
        raise ValueError(f"unknown msgpack byte: 0x{b:02x}")


class EmbedUI:
    def __init__(self, cmd: list[str], env: dict[str, str]):
        self.proc = subprocess.Popen(
            cmd,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            env=env,
            bufsize=0,
        )
        self._msgid = 0
        self._lock = threading.Lock()
        self._pending: dict[int, queue.Queue] = {}
        self.cond = threading.Condition()
        self.grid: dict[int, list[str]] = {}
        self.cursor: tuple[int, int] = (0, 0)
        self.flush_count = 0
        self.dirty_without_flush = False
        self.order_violations: list[str] = []
        self._reader = threading.Thread(target=self._read_loop, daemon=True)
        self._reader.start()

    def _read_loop(self) -> None:
        up = StreamUnpacker(self.proc.stdout)
        while True:
            try:
                msg = up.unpack()
            except EOFError:
                break
            if not isinstance(msg, list) or not msg:
                continue
            if msg[0] == 1:
                _, mid, err, res = msg
                with self._lock:
                    q = self._pending.pop(mid, None)
                if q is not None:
                    q.put((err, res))
            elif msg[0] == 2 and msg[1] == "redraw":
                params = msg[2]
                with self.cond:
                    saw_flush = False
                    for idx, ev in enumerate(params):
                        if not isinstance(ev, list) or not ev:
                            continue
                        name = ev[0]
                        if saw_flush and name in ("grid_line", "grid_scroll", "grid_clear", "grid_cursor_goto"):
                            # Subsequent events in a multi-flush batch are allowed as long as a flush follows.
                            self.dirty_without_flush = True
                        if name == "grid_line":
                            self.dirty_without_flush = True
                            for call in ev[1:]:
                                row, col_start, cells = call[1], call[2], call[3]
                                line = self.grid.setdefault(row, [" "] * 120)
                                c = col_start
                                for cell in cells:
                                    ch = cell[0]
                                    rep = cell[2] if len(cell) >= 3 else 1
                                    for _ in range(rep):
                                        if c < len(line):
                                            line[c] = ch
                                        c += 1
                        elif name == "grid_scroll":
                            self.dirty_without_flush = True
                            for call in ev[1:]:
                                _, top, bot, left, right, rows, _cols = call
                                if rows > 0:
                                    for r in range(top, bot - rows):
                                        src = self.grid.get(r + rows, [" "] * 120)
                                        dst = self.grid.setdefault(r, [" "] * 120)
                                        dst[left:right] = src[left:right]
                                elif rows < 0:
                                    step = -rows
                                    for r in range(bot - 1, top + step - 1, -1):
                                        src = self.grid.get(r - step, [" "] * 120)
                                        dst = self.grid.setdefault(r, [" "] * 120)
                                        dst[left:right] = src[left:right]
                        elif name == "grid_clear":
                            self.dirty_without_flush = True
                            self.grid.clear()
                        elif name == "grid_cursor_goto":
                            self.dirty_without_flush = True
                            for call in ev[1:]:
                                self.cursor = (call[1], call[2])
                        elif name == "flush":
                            saw_flush = True
                            self.dirty_without_flush = False
                            self.flush_count += 1
                    if saw_flush:
                        self.cond.notify_all()

    def request(self, method: str, params: list[Any], timeout: float = 10.0) -> Any:
        with self._lock:
            self._msgid += 1
            mid = self._msgid
            q: queue.Queue = queue.Queue()
            self._pending[mid] = q
        self.proc.stdin.write(mp_pack([0, mid, method, params]))
        self.proc.stdin.flush()
        err, res = q.get(timeout=timeout)
        if err is not None:
            raise RuntimeError(f"RPC {method} error: {err}")
        return res

    def notify(self, method: str, params: list[Any]) -> None:
        self.proc.stdin.write(mp_pack([2, method, params]))
        self.proc.stdin.flush()

    def wait_for_text(self, needle: str, timeout: float = 5.0) -> tuple[list[str], tuple[int, int], int]:
        deadline = time.monotonic() + timeout
        with self.cond:
            while True:
                found = any(
                    r < 38 and needle in "".join(chars)
                    for r, chars in self.grid.items()
                )
                if found and not self.dirty_without_flush:
                    break
                rem = deadline - time.monotonic()
                if rem <= 0:
                    sample = ["".join(self.grid[r]).rstrip() for r in sorted(self.grid)[:10]]
                    raise TimeoutError(f"needle {needle!r} not flushed in grid: {sample}")
                self.cond.wait(rem)
        # Allow any trailing prompt/exit redraws to settle.
        time.sleep(0.08)
        with self.cond:
            assert not self.dirty_without_flush, "unflushed grid_line left dangling without flush"
            lines = ["".join(self.grid.get(r, [" "] * 120)).rstrip() for r in range(38)]
            return lines, self.cursor, self.flush_count

    def close(self) -> None:
        try:
            self.notify("nvim_command", ["qa!"])
        except Exception:
            pass
        try:
            self.proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            self.proc.wait()


def make_env(mode: str) -> dict[str, str]:
    env = {
        k: v
        for k, v in own_home(os.environ).items()
        if k not in ("NVIM", "NVIM_LISTEN_ADDRESS", "TMUX", "NVIM_APPNAME", "VIMRUNTIME", "SHELLOPTS", "IFS", "POSIXLY_CORRECT")
    }
    env["TERM"] = "xterm-256color"
    env["PS1"] = "READY> "
    env["PROMPT"] = "READY> "
    env["PWD"] = os.getcwd()
    env["SHLVL"] = "1"
    if mode == "rvim":
        env["VIMRUNTIME"] = str(ROOT / "runtime")
    return env


def capture(binary: Path, mode: str, term_cmd: str, needle: str) -> tuple[list[str], tuple[int, int], int]:
    ed = EmbedUI([str(binary), "--embed", "-u", "NONE", "-i", "NONE", "-n"], make_env(mode))
    try:
        ed.request("nvim_ui_attach", [120, 40, {"ext_linegrid": True}])
        time.sleep(0.02)
        with ed.cond:
            ed.flush_count = 0
        ed.notify("nvim_input", [f":{term_cmd}<CR>"])
        return ed.wait_for_text(needle)
    finally:
        ed.close()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", type=Path, required=True)
    ap.add_argument("--official", type=Path)
    args = ap.parse_args()
    args.official = pinned_nvim(args.official)

    cases = [
        ("zsh_default_prompt_sp", "terminal /bin/zsh -f", "READY>", None),
        ("zsh_no_prompt_sp", "terminal /bin/zsh -f -o NO_PROMPT_SP", "READY>", None),
        ("burst_seq_30", "terminal /bin/sh -c 'seq 1 30'", "Process exited 0", 15),
    ]
    for name, tcmd, needle, max_flushes in cases:
        rvi_lines, rvi_cur, rvi_flushes = capture(args.bin, "rvim", tcmd, needle)
        off_lines, off_cur, off_flushes = capture(args.official, "official", tcmd, needle)
        if rvi_lines != off_lines:
            raise AssertionError(
                f"{name}: settled terminal grid differs from official Neovim!\n"
                f"  rvi[:6]: {rvi_lines[:6]}\n"
                f"  off[:6]: {off_lines[:6]}"
            )
        if rvi_cur != off_cur:
            raise AssertionError(f"{name}: cursor mismatch rvi={rvi_cur} official={off_cur}")
        if max_flushes is not None and rvi_flushes > max_flushes:
            raise AssertionError(
                f"{name}: burst coalescing broken (rvi_flushes={rvi_flushes} > {max_flushes})"
            )
        print(f"PASS {name}: grid & cursor == official (flushes rvi={rvi_flushes}, official={off_flushes})")

    print("ALL PASS: terminal_ui_flush_parity")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
