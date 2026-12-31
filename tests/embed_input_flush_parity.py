#!/usr/bin/env python3
"""Functional and UI protocol parity verification for event-loop 0ms poll coalescing
and synchronous `uv_try_write` fast-path in `--embed` mode.

Verifies against official Neovim 0.12.6 (`$NVIM_0126`):
  1. Ctrl-C interrupt latency on `:sleep 10`, infinite Vimscript `while 1`, and long `:g`.
  2. Typeahead ordering across burst `nvim_input` notifications.
  3. Macros (`@a`) and `.` repeat fidelity.
  4. `--embed` RPC latency (`nvim_eval`), timer (`timer_start(5)`), and `jobstart` callbacks.
  5. UI `redraw` protocol event sequence (`grid_line`, `grid_cursor_goto`, `flush`) parity
     for an edit sequence (`rx`, `j`, `x`, `u`).
"""
from __future__ import annotations

import argparse
import os
import queue
import statistics
import struct
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path
from typing import Any

from _editor_env import without_time
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from _mode_harness import assert_startup_mode, lua_env  # noqa: E402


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
        elif obj > 0:
            out.append(0xCF)
            out.extend(struct.pack(">Q", obj))
        elif -128 <= obj < 0:
            out.append(0xD0)
            out.extend(struct.pack(">b", obj))
        elif -32768 <= obj < 0:
            out.append(0xD1)
            out.extend(struct.pack(">h", obj))
        elif -2147483648 <= obj < 0:
            out.append(0xD2)
            out.extend(struct.pack(">i", obj))
        else:
            out.append(0xD3)
            out.extend(struct.pack(">q", obj))
    elif isinstance(obj, float):
        out.append(0xCB)
        out.extend(struct.pack(">d", obj))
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
    elif isinstance(obj, (bytes, bytearray)):
        n = len(obj)
        if n < 256:
            out.extend((0xC4, n))
        elif n < 65536:
            out.append(0xC5)
            out.extend(struct.pack(">H", n))
        else:
            out.append(0xC6)
            out.extend(struct.pack(">I", n))
        out.extend(obj)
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


class EmbedSession:
    def __init__(self, cmd: list[str], env: dict[str, str], capture_redraw: bool = False):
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
        self.flush_cond = threading.Condition()
        self.flush_count = 0
        self.last_flush_ns = 0
        self.capture_redraw = capture_redraw
        self.redraw_events: list[Any] = []
        # How many of them came before the last reply: later ones are of the idle editor.
        self.events_at_reply = 0
        self.busy: queue.Queue = queue.Queue()
        self._reader = threading.Thread(target=self._read_loop, daemon=True)
        self._reader.start()

    def _read_loop(self) -> None:
        up = StreamUnpacker(self.proc.stdout)
        while True:
            try:
                msg = up.unpack()
            except EOFError:
                with self._lock:
                    waiting, self._pending = self._pending, {}
                for q in waiting.values():
                    q.put((EOFError, None))
                break
            if not isinstance(msg, list) or not msg:
                continue
            kind = msg[0]
            if kind == 1:
                _, mid, err, res = msg
                with self.flush_cond:
                    self.events_at_reply = len(self.redraw_events)
                with self._lock:
                    q = self._pending.pop(mid, None)
                if q is not None:
                    q.put((err, res))
            elif kind == 2:
                _, method, params = msg
                if method == "busy":
                    self.busy.put(params)
                elif method == "redraw":
                    now_ns = time.perf_counter_ns()
                    has_flush = any(isinstance(ev, list) and ev and ev[0] == "flush" for ev in params)
                    with self.flush_cond:
                        if self.capture_redraw:
                            self.redraw_events.append(params)
                        if has_flush:
                            self.flush_count += 1
                            self.last_flush_ns = now_ns
                            self.flush_cond.notify_all()

    def request(self, method: str, params: list[Any], timeout: float = 10.0) -> Any:
        with self._lock:
            self._msgid += 1
            mid = self._msgid
            q: queue.Queue = queue.Queue()
            self._pending[mid] = q
        self.proc.stdin.write(mp_pack([0, mid, method, params]))
        self.proc.stdin.flush()
        err, res = q.get(timeout=timeout)
        if err is EOFError:
            raise ConnectionResetError("the editor ended")
        if err is not None:
            raise RuntimeError(f"RPC {method} error: {err}")
        return res

    def attach_ui(self, width: int, height: int, options: dict[str, Any], timeout: float = 30.0) -> None:
        """Attach a UI and wait until the editor has started. The reply to nvim_ui_attach comes before
        the startup files are read: what a test changes on disk right after it may be read by then or not."""
        self.request("nvim_ui_attach", [width, height, options], timeout)
        deadline = time.monotonic() + timeout
        while self.request("nvim_get_vvar", ["vim_did_enter"], timeout) != 1:
            if time.monotonic() > deadline:
                raise TimeoutError("the editor has not started")
            time.sleep(0.002)

    def request_later(self, method: str, params: list[Any]) -> None:
        """Sends a request without a wait for its reply, which may only come after more keys."""
        with self._lock:
            self._msgid += 1
            mid = self._msgid
        self.proc.stdin.write(mp_pack([0, mid, method, params]))
        self.proc.stdin.flush()

    def notify(self, method: str, params: list[Any]) -> None:
        self.proc.stdin.write(mp_pack([2, method, params]))
        self.proc.stdin.flush()

    def wait_flush(self, after_count: int, timeout: float = 5.0) -> int:
        deadline = time.monotonic() + timeout
        with self.flush_cond:
            while self.flush_count <= after_count:
                rem = deadline - time.monotonic()
                if rem <= 0:
                    raise TimeoutError(f"flush timeout (count={self.flush_count}, want>{after_count})")
                self.flush_cond.wait(rem)
            return self.last_flush_ns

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


def merged_runtime(tmp: Path, binary: Path) -> Path:
    rt = tmp / "runtime"
    if rt.exists():
        return rt
    rt.mkdir(parents=True)
    for entry in (ROOT / "runtime").iterdir():
        (rt / entry.name).symlink_to(entry)
    for cand in (
        ROOT / "build" / "reovim" / "lib" / "nvim" / "parser",
        binary.resolve().parent.parent / "lib" / "nvim" / "parser",
        pinned_nvim().parent.parent / "lib/nvim/parser",
    ):
        if cand.is_dir():
            (rt / "parser").symlink_to(cand)
            break
    return rt


def make_env(tmp: Path, binary: Path, mode: str, trace: Path | None) -> tuple[list[str], dict[str, str]]:
    sub = tmp / f"env_{mode}"
    for d in ("cfg/nvim", "data", "state", "cache"):
        (sub / d).mkdir(parents=True, exist_ok=True)
    (sub / "cfg/nvim/init.lua").write_text("-- minimal lua init\n", encoding="utf-8")
    base = {
        k: v
        for k, v in os.environ.items()
        if k not in ("NVIM", "NVIM_LISTEN_ADDRESS", "TMUX", "NVIM_APPNAME", "VIMRUNTIME")
    }
    base.update(
        {
            "XDG_CONFIG_HOME": str(sub / "cfg"),
            "XDG_DATA_HOME": str(sub / "data"),
            "XDG_STATE_HOME": str(sub / "state"),
            "XDG_CACHE_HOME": str(sub / "cache"),
            "TERM": "xterm-256color",
        }
    )
    if mode == "rvim":
        base["VIMRUNTIME"] = str(merged_runtime(tmp, binary))
        env = lua_env(base, trace_path=trace)
    else:
        env = dict(base, NVIM_APPNAME="nvim")
    # A parse that runs out of its 3 ms goes on after the next redraw, which moves the colors to another flush.
    whole_parse = "let g:_ts_force_sync_parsing = v:true"
    return [str(binary), "--embed", "-i", "NONE", "-n", "--cmd", whole_parse], env


def normalize_redraw(batches: list[Any]) -> list[tuple[str, Any]]:
    """Extract semantic UI redraw events (event name + grid_line text/coords + cursor + flush)."""
    out: list[tuple[str, Any]] = []
    for batch in batches:
        for ev in batch:
            if not isinstance(ev, list) or not ev:
                continue
            name = ev[0]
            if name == "grid_line":
                # Keep (grid, row, col_start, cell_text_sequence, wrap)
                rows = []
                for call in ev[1:]:
                    grid, row, col_start, cells = call[0], call[1], call[2], call[3]
                    text = "".join(c[0] * (c[2] if len(c) >= 3 else 1) for c in cells)
                    rows.append((grid, row, col_start, text))
                out.append(("grid_line", rows))
            elif name in ("grid_cursor_goto", "flush"):
                out.append((name, ev[1:]))
    return out


def interrupt_ms(ed: EmbedSession, command: str) -> float:
    """Start `command`, interrupt it with Ctrl-C and return how long the next request had to wait.

    The Ctrl-C goes out only once the command runs (read before it, it would interrupt nothing), and
    the interrupt is over on return: until the main loop has seen it, nvim and rvim drop typed keys.
    """
    ed.request("nvim_command", ["let g:typed = 0 | nnoremap <F5> <Cmd>let g:typed = 1<CR>"])
    ed.notify("nvim_command", [f"call rpcnotify(0, 'busy') | {command}"])
    ed.busy.get(timeout=10)
    start = time.perf_counter()
    ed.notify("nvim_input", ["<C-c>"])
    assert ed.request("nvim_eval", ["1+1"], timeout=5.0) == 2
    waited = (time.perf_counter() - start) * 1000
    deadline = time.monotonic() + 10
    while ed.request("nvim_eval", ["g:typed"]) == 0:
        assert time.monotonic() < deadline, f"keys are still dropped 10 s after Ctrl-C on {command!r}"
        ed.request("nvim_input", ["<F5>"])
    return waited


def verify_binary(binary: Path, tmp: Path, mode: str) -> list[tuple[str, Any]]:
    trace = tmp / f"trace_{mode}.jsonl"
    cmd, env = make_env(tmp, binary, mode, trace if mode == "rvim" else None)
    sample = tmp / "sample.lua"
    sample.write_text("\n".join(f"local v{i} = {i} + 1" for i in range(1, 21)) + "\n", encoding="utf-8")

    ed = EmbedSession(cmd, env, capture_redraw=True)
    try:
        ed.request("nvim_ui_attach", [80, 24, {"ext_linegrid": True}])

        # 1) Ctrl-C on :sleep 10
        dt_sleep = interrupt_ms(ed, "sleep 10")
        assert dt_sleep < 500, f"{mode} :sleep Ctrl-C slow: {dt_sleep:.1f}ms"

        # 2) Ctrl-C on infinite Vimscript while loop
        dt_while = interrupt_ms(ed, "while 1 | endwhile")
        assert dt_while < 500, f"{mode} while Ctrl-C slow: {dt_while:.1f}ms"

        # 3) Ctrl-C on long :g
        ed.request("nvim_buf_set_lines", [0, 0, -1, False, ["aaaa"] * 30000])
        dt_g = interrupt_ms(ed, "1,$g/a/s/a/b/g")
        assert dt_g < 1000, f"{mode} :g Ctrl-C slow: {dt_g:.1f}ms"
        ed.request("nvim_command", ["redraw!"])

        # 4) Typeahead ordering across burst nvim_input calls
        ed.request("nvim_buf_set_lines", [0, 0, -1, False, [""]])
        ed.notify("nvim_input", ["i"])
        for ch in "abcdefghijklmnopqrst":
            ed.notify("nvim_input", [ch])
        ed.notify("nvim_input", ["<Esc>0x"])
        ed.request("nvim_feedkeys", ["", "x", False])
        line = ed.request("nvim_buf_get_lines", [0, 0, 1, False])[0]
        assert line == "bcdefghijklmnopqrst", f"{mode} typeahead mismatch: {line!r}"

        # 5) Macros & '.' repeat
        ed.request("nvim_buf_set_lines", [0, 0, -1, False, ["a", "b", "c", "d", "e"]])
        ed.request("nvim_win_set_cursor", [0, [1, 0]])
        ed.notify("nvim_input", ["qaA!<Esc>jq3@a"])
        ed.request("nvim_feedkeys", ["", "x", False])
        assert ed.request("nvim_buf_get_lines", [0, 0, -1, False]) == ["a!", "b!", "c!", "d!", "e"]
        ed.request("nvim_win_set_cursor", [0, [1, 0]])
        ed.notify("nvim_input", ["rxj.j."])
        ed.request("nvim_feedkeys", ["", "x", False])
        assert ed.request("nvim_buf_get_lines", [0, 0, -1, False]) == ["x!", "x!", "x!", "d!", "e"]

        # 6) RPC latency, timer, job callbacks
        rpc_us = []
        for _ in range(30):
            t0 = time.perf_counter_ns()
            assert ed.request("nvim_eval", ["1+1"]) == 2
            rpc_us.append((time.perf_counter_ns() - t0) / 1000.0)

        ed.request("nvim_command", ["let g:t_fired = 0 | let g:j_out = ''"])
        t0 = time.perf_counter()
        ed.request("nvim_command", ["call timer_start(5, {-> execute('let g:t_fired = 1')})"])
        while ed.request("nvim_eval", ["g:t_fired"]) == 0:
            if time.perf_counter() - t0 > 2.0:
                raise TimeoutError(f"{mode} timer timeout")
            time.sleep(0.002)
        dt_timer = (time.perf_counter() - t0) * 1000

        t0 = time.perf_counter()
        ed.request(
            "nvim_command",
            ["call jobstart(['/bin/echo', 'ok'], {'on_stdout': {j,d,e -> execute('let g:j_out .= join(d, \"\")')}})"],
        )
        while ed.request("nvim_eval", ["g:j_out"]) != "ok":
            if time.perf_counter() - t0 > 2.0:
                raise TimeoutError(f"{mode} job timeout")
            time.sleep(0.002)
        dt_job = (time.perf_counter() - t0) * 1000

        # 6b) systemlist() with stdin input (exercises wstream_write + post-write set_write_cb stdin close)
        sys_out = ed.request("nvim_eval", ["systemlist(['/bin/cat'], ['hello', 'world'])"], timeout=5.0)
        assert sys_out == ["hello", "world"], f"{mode} systemlist stdin mismatch: {sys_out!r}"

        # 6c) vim.wait() timeout must always be honored without hanging in kevent
        t0 = time.perf_counter()
        wait_res = ed.request(
            "nvim_eval",
            ["wait(120, {-> 0}, 10)"],
            timeout=5.0,
        )
        dt_wait = (time.perf_counter() - t0) * 1000
        assert wait_res == -1, f"{mode} wait() did not time out with -1: {wait_res!r}"
        assert 80.0 <= dt_wait <= 1500.0, f"{mode} wait(120) elapsed out of bounds: {dt_wait:.1f}ms"

        # 7) Capture UI redraw events on deterministic edit sequence
        ed.request("nvim_command", [f"edit! {sample}"])
        ed.request("nvim_win_set_cursor", [0, [1, 0]])
        ed.request("nvim_command", ["redraw!"])
        time.sleep(0.05)
        with ed.flush_cond:
            ed.redraw_events.clear()
        # Every key is drawn in full before the next one is typed: a key read earlier would join the
        # redraw. nvim flushes 'showcmd' first, then its removal ("dl" in between for x), then the text.
        for key, flushes in (("rx", 2), ("j", 2), ("x", 3), ("u", 2)):
            with ed.flush_cond:
                c = ed.flush_count
            ed.notify("nvim_input", [key])
            ed.wait_flush(c + flushes - 1)
        ed.request("nvim_eval", ["1"])
        with ed.flush_cond:
            ui_events = normalize_redraw(list(ed.redraw_events))

        print(
            f"[PASS] {mode:8s}: sleep_c={dt_sleep:.1f}ms while_c={dt_while:.1f}ms "
            f"g_c={dt_g:.1f}ms rpc_med={statistics.median(rpc_us):.1f}us "
            f"timer5={dt_timer:.1f}ms job={dt_job:.1f}ms ui_events={len(ui_events)}"
        )
    finally:
        ed.close()

    if mode == "rvim":
        assert_startup_mode(trace, "lua", context="embed_input_flush_parity")
    return ui_events


def _normalize_undo_age(events: list[tuple[str, Any]]) -> list[tuple[str, Any]]:
    """Drop the wall-clock part of undo status text."""
    out: list[tuple[str, Any]] = []
    for name, payload in events:
        if name == "grid_line":
            out.append(
                (
                    name,
                    [
                        (g, r, c, without_time(txt))
                        for g, r, c, txt in payload
                    ],
                )
            )
        else:
            out.append((name, payload))
    return out


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--bin", type=Path, default=ROOT / "build/reovim/bin/nvim")
    args = ap.parse_args()
    binary = args.bin.resolve()
    official = pinned_nvim()
    if not official.is_file():
        print(f"[SKIP] Neovim 0.12.6 oracle not found at {official}")

    with tempfile.TemporaryDirectory(prefix="embed_flush_parity_") as td:
        tmp = Path(td)
        rv_ui = verify_binary(binary, tmp, "rvim")
        assert any(name == "grid_line" for name, _ in rv_ui), "missing grid_line events"
        assert sum(1 for name, _ in rv_ui if name == "flush") >= 4, "missing flush events"
        if official.is_file():
            off_ui = verify_binary(official, tmp, "official")
            assert _normalize_undo_age(rv_ui) == _normalize_undo_age(off_ui), (
                f"UI redraw mismatch vs official!\nrvim={rv_ui}\nofficial={off_ui}"
            )
    print("embed_input_flush_parity: ALL PASS")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
