#!/usr/bin/env python3
"""`:terminal` output that never stops leaves room for keys, and nothing of it is lost or changed (T1.3).

Checks against official Neovim 0.12.6 (`oracle_path()`) and optional v0.5.0 baseline (`argv[2]`):
  1. 10 MiB `:terminal` flood run in alternating turns across v0.5.0 (if given), this binary, and
     nvim 0.12.6: prints MB/s of the 10 MiB flood and p50/p99/worst key-to-echo latency (idle and
     during the flood). Fails if this binary is >5% slower than v0.5.0 on the 10 MiB flood or if
     flood key-to-echo p50 >= 16 ms, or if output order/screen/scrollback/exit/on_exit/TermClose
     differ from nvim 0.12.6.
  2. `TermRequest` sequences spanning throttle boundaries match nvim 0.12.6.
  3. Mid-burst `:bd!` and `:bw!` terminate cleanly without hang or error.
  4. Rapid events, user keys, `:redraw`, `nvim__redraw`, and `vim.wait` are drawn at once, as in nvim.

usage: terminal_throttle_parity.py <rvim> [v050_rvim]
"""

from __future__ import annotations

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

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
TEN_MIB_BYTES = 131_072 * 80  # 10,485,760 bytes
ALPHABET = "abcdefghijklmnopqrstuvwxyz0123456789"
BENCH_ROUNDS = 3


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


def isolated_env(binary: Path, home: Path) -> dict[str, str]:
    home.mkdir(parents=True, exist_ok=True)
    xdg = home / "xdg"
    for sub in ("config", "data", "state", "cache"):
        (xdg / sub).mkdir(parents=True, exist_ok=True)
    return editor_env(
        binary,
        home=home,
        XDG_CONFIG_HOME=str(xdg / "config"),
        XDG_DATA_HOME=str(xdg / "data"),
        XDG_STATE_HOME=str(xdg / "state"),
        XDG_CACHE_HOME=str(xdg / "cache"),
        TERM="xterm-256color",
    )


class EmbedClient:
    def __init__(self, binary: Path, home: Path, cols: int = 100, rows: int = 30) -> None:
        self.cols = cols
        self.rows = rows
        self.proc = subprocess.Popen(
            [str(binary), "--embed", "--clean", "-i", "NONE", "-n"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            env=isolated_env(binary, home),
            bufsize=0,
        )
        self._msgid = 0
        self._lock = threading.Lock()
        self._pending: dict[int, queue.Queue] = {}
        self.cond = threading.Condition()
        self.grid: dict[int, list[str]] = {}
        self.cursor: tuple[int, int] = (0, 0)
        self.flush_count = 0
        self.dirty = False
        self._reader = threading.Thread(target=self._read_loop, daemon=True)
        self._reader.start()
        self.request("nvim_ui_attach", [cols, rows, {"ext_linegrid": True}])

    def _read_loop(self) -> None:
        assert self.proc.stdout is not None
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
                with self.cond:
                    saw_flush = False
                    for ev in msg[2]:
                        if not isinstance(ev, list) or not ev:
                            continue
                        name = ev[0]
                        if name == "grid_line":
                            self.dirty = True
                            for call in ev[1:]:
                                row, col_start, cells = call[1], call[2], call[3]
                                line = self.grid.setdefault(row, [" "] * self.cols)
                                c = col_start
                                for cell in cells:
                                    ch = cell[0]
                                    rep = cell[2] if len(cell) >= 3 else 1
                                    for _ in range(rep):
                                        if c < self.cols:
                                            line[c] = ch
                                        c += 1
                        elif name == "grid_scroll":
                            self.dirty = True
                            for call in ev[1:]:
                                _, top, bot, left, right, rows, _ = call
                                if rows > 0:
                                    for r in range(top, bot - rows):
                                        src = self.grid.get(r + rows, [" "] * self.cols)
                                        dst = self.grid.setdefault(r, [" "] * self.cols)
                                        dst[left:right] = src[left:right]
                                elif rows < 0:
                                    step = -rows
                                    for r in range(bot - 1, top + step - 1, -1):
                                        src = self.grid.get(r - step, [" "] * self.cols)
                                        dst = self.grid.setdefault(r, [" "] * self.cols)
                                        dst[left:right] = src[left:right]
                        elif name == "grid_clear":
                            self.dirty = True
                            self.grid.clear()
                        elif name == "grid_cursor_goto":
                            self.dirty = True
                            for call in ev[1:]:
                                self.cursor = (call[1], call[2])
                        elif name == "flush":
                            saw_flush = True
                            self.dirty = False
                            self.flush_count += 1
                    if saw_flush:
                        self.cond.notify_all()

    def request(self, method: str, params: list[Any], timeout: float = 20.0) -> Any:
        assert self.proc.stdin is not None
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
        assert self.proc.stdin is not None
        self.proc.stdin.write(mp_pack([2, method, params]))
        self.proc.stdin.flush()

    def wait_until(self, pred, timeout: float = 10.0) -> float:
        deadline = time.monotonic() + timeout
        with self.cond:
            while not pred():
                rem = deadline - time.monotonic()
                if rem <= 0:
                    raise TimeoutError("condition not met before timeout")
                self.cond.wait(rem)
            return time.monotonic()

    def cell(self, row: int, col: int) -> str:
        line = self.grid.get(row)
        if line is None or col >= len(line):
            return " "
        return line[col]

    def row_text(self, row: int) -> str:
        return "".join(self.grid.get(row, [" "] * self.cols)).rstrip()

    def close(self) -> None:
        try:
            self.notify("nvim_command", ["qa!"])
        except Exception:
            pass
        try:
            self.proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            self.proc.wait()


def stats_ms(samples: list[float]) -> tuple[float, float, float]:
    ordered = sorted(samples)
    n = len(ordered)
    p50 = statistics.median(ordered)
    p99 = ordered[min(n - 1, max(0, int((n - 1) * 0.99 + 0.9999)))]
    worst = ordered[-1]
    return p50, p99, worst


def write_gen10m(path: Path) -> None:
    # 131,072 lines * 80 bytes = 10,485,760 bytes (exactly 10 MiB) + sentinel line, exit 42.
    path.write_text(
        "import sys\n"
        "chunk = []\n"
        "for i in range(131072):\n"
        "    chunk.append(f'L{i:06d}:' + ('a' * 71) + '\\n')\n"
        "    if len(chunk) == 512:\n"
        "        sys.stdout.write(''.join(chunk))\n"
        "        sys.stdout.flush()\n"
        "        chunk.clear()\n"
        "sys.stdout.write('DONE_10MIB_END\\n')\n"
        "sys.stdout.flush()\n"
        "sys.exit(42)\n",
        encoding="utf-8",
    )


def run_10mib_throughput_and_parity(binary: Path, home: Path, gen: Path, verify_order: bool) -> dict[str, Any]:
    """Run an unperturbed 10 MiB `:terminal` flood and return MB/s + full parity metadata."""
    home.mkdir(parents=True, exist_ok=True)
    ed = EmbedClient(binary, home, cols=100, rows=30)
    try:
        ed.request(
            "nvim_exec_lua",
            [
                """
                local py, gen, verify = ...
                local term_buf = vim.api.nvim_get_current_buf()
                vim.bo[term_buf].scrollback = 200
                _G.t13 = {
                  t_first_ns = nil,
                  t_exit_ns = nil,
                  stdout_eof = false,
                  eof_before_exit = false,
                  exit_code = -1,
                  termclose_status = -1,
                  expected_idx = 0,
                  order_errors = 0,
                  saw_done = false,
                  done = false,
                  term_buf = term_buf,
                }
                vim.api.nvim_create_autocmd('TermClose', {
                  buffer = term_buf,
                  callback = function()
                    _G.t13.termclose_status = vim.v.event.status
                  end,
                })
                local leftover = ''
                local opts = {
                  on_exit = function(_, code)
                    _G.t13.t_exit_ns = vim.uv.hrtime()
                    _G.t13.eof_before_exit = _G.t13.stdout_eof
                    _G.t13.exit_code = code
                    _G.t13.done = true
                  end,
                }
                if verify then
                  opts.on_stdout = function(_, data)
                    if not _G.t13.t_first_ns then
                      _G.t13.t_first_ns = vim.uv.hrtime()
                    end
                    if #data == 1 and data[1] == '' then
                      _G.t13.stdout_eof = true
                      return
                    end
                    for idx, part in ipairs(data) do
                      local piece = (idx == 1 and leftover or '') .. part
                      if idx == 1 then leftover = '' end
                      if idx < #data then
                        local clean = piece:gsub('\\r+$', '')  -- a full pty of macOS can repeat the CR
                        if clean == 'DONE_10MIB_END' then
                          _G.t13.saw_done = true
                        elseif clean ~= '' then
                          local want = ('L%06d:'):format(_G.t13.expected_idx)
                          if #clean ~= 79 or clean:sub(1, 8) ~= want then
                            _G.t13.order_errors = _G.t13.order_errors + 1
                          end
                          _G.t13.expected_idx = _G.t13.expected_idx + 1
                        end
                      else
                        leftover = piece
                      end
                    end
                  end
                else
                  opts.on_stdout = function()
                    if not _G.t13.t_first_ns then
                      _G.t13.t_first_ns = vim.uv.hrtime()
                    end
                  end
                end
                vim.fn.termopen({ py, gen }, opts)
                """,
                [sys.executable, str(gen), verify_order],
            ],
        )
        deadline = time.monotonic() + 45.0
        while time.monotonic() < deadline:
            if ed.request("nvim_exec_lua", ["return _G.t13.done", []]):
                break
            time.sleep(0.02)
        else:
            raise TimeoutError(f"10 MiB terminal job timed out for {binary}")

        time.sleep(0.06)
        res = ed.request(
            "nvim_exec_lua",
            [
                """
                local lines = vim.api.nvim_buf_get_lines(_G.t13.term_buf, 0, -1, false)
                local tail = {}
                for i = math.max(1, #lines - 19), #lines do
                  tail[#tail + 1] = lines[i]
                end
                local dt_s = ((_G.t13.t_exit_ns or 0) - (_G.t13.t_first_ns or 0)) / 1e9
                return {
                  dt_s = dt_s,
                  exit_code = _G.t13.exit_code,
                  termclose_status = _G.t13.termclose_status,
                  eof_before_exit = _G.t13.eof_before_exit,
                  expected_idx = _G.t13.expected_idx,
                  order_errors = _G.t13.order_errors,
                  saw_done = _G.t13.saw_done,
                  tail = tail,
                }
                """,
                [],
            ],
        )
        dt_s = max(float(res["dt_s"]), 1e-6)
        res["mb_s"] = (TEN_MIB_BYTES / (1024.0 * 1024.0)) / dt_s
        return res
    finally:
        ed.close()


def run_key_to_echo(binary: Path, home: Path, gen: Path) -> tuple[list[float], list[float]]:
    """Measure key-to-echo latencies (ms) when idle and while a 10 MiB `:terminal` flood runs."""
    home.mkdir(parents=True, exist_ok=True)
    ed = EmbedClient(binary, home, cols=100, rows=30)
    try:
        ed.request(
            "nvim_exec_lua",
            [
                """
                vim.wo.number = false
                vim.wo.relativenumber = false
                vim.wo.signcolumn = 'no'
                vim.wo.foldcolumn = '0'
                vim.api.nvim_buf_set_lines(0, 0, -1, false, { '' })
                vim.cmd('redraw!')
                """,
                [],
            ],
        )
        time.sleep(0.03)

        # 1. Idle key-to-echo in Insert mode (20 keys).
        ed.notify("nvim_input", ["i"])
        time.sleep(0.03)
        idle_ms: list[float] = []
        for idx in range(20):
            ch = ALPHABET[idx % len(ALPHABET)]
            t0 = time.monotonic()
            ed.notify("nvim_input", [ch])
            t1 = ed.wait_until(
                lambda col=idx, want=ch: ed.cell(0, col) == want and not ed.dirty,
                timeout=5.0,
            )
            idle_ms.append((t1 - t0) * 1000.0)
            time.sleep(0.005)
        ed.notify("nvim_input", ["<Esc>"])
        time.sleep(0.03)

        # 2. Flood key-to-echo in Insert mode (top split) while bottom `:terminal` floods 10 MiB.
        ed.request(
            "nvim_exec_lua",
            [
                """
                local py, gen = ...
                vim.api.nvim_buf_set_lines(0, 0, -1, false, { '' })
                vim.cmd('botright 10split')
                local term_buf = vim.api.nvim_create_buf(true, false)
                vim.api.nvim_win_set_buf(0, term_buf)
                vim.bo[term_buf].scrollback = 200
                _G.t13_lat = { started = false, done = false }
                vim.fn.termopen({ py, gen }, {
                  on_stdout = function()
                    _G.t13_lat.started = true
                  end,
                  on_exit = function()
                    _G.t13_lat.done = true
                  end,
                })
                vim.cmd('wincmd k')
                vim.wo.number = false
                vim.wo.relativenumber = false
                vim.wo.signcolumn = 'no'
                vim.wo.foldcolumn = '0'
                vim.api.nvim_win_set_cursor(0, {1, 0})
                """,
                [sys.executable, str(gen)],
            ],
        )
        ed.notify("nvim_input", ["i"])
        start_wait = time.monotonic()
        while time.monotonic() - start_wait < 10.0:
            if ed.request("nvim_exec_lua", ["return _G.t13_lat.started", []]):
                break
            time.sleep(0.002)

        flood_ms: list[float] = []
        for idx in range(36):
            if ed.request("nvim_exec_lua", ["return _G.t13_lat.done", []]):
                break
            ch = ALPHABET[idx % len(ALPHABET)]
            t0 = time.monotonic()
            ed.notify("nvim_input", [ch])
            t1 = ed.wait_until(
                lambda col=idx, want=ch: ed.cell(0, col) == want and not ed.dirty,
                timeout=10.0,
            )
            flood_ms.append((t1 - t0) * 1000.0)
            time.sleep(0.002)

        deadline = time.monotonic() + 30.0
        while time.monotonic() < deadline:
            if ed.request("nvim_exec_lua", ["return _G.t13_lat.done", []]):
                break
            time.sleep(0.02)

        return idle_ms, flood_ms
    finally:
        ed.close()


def run_termrequest_burst(binary: Path, home: Path) -> dict[str, Any]:
    """Emit >100 KiB with OSC TermRequest sequences placed across throttle boundaries."""
    home.mkdir(parents=True, exist_ok=True)
    gen = home / "gen_req.py"
    gen.write_text(
        "import sys\n"
        "def emit(s):\n"
        "    sys.stdout.write(s)\n"
        "    sys.stdout.flush()\n"
        "pad_line = ('P' * 79) + '\\n'\n"
        "emit(pad_line * 204)\n"
        "emit('X' * 56)\n"
        "emit('\\x1b]999;boundary_16k\\x07\\n')\n"
        "emit(pad_line * 204)\n"
        "emit('\\x1b]999;boundary_32k\\x1b\\\\\\n')\n"
        "emit(pad_line * 400)\n"
        "emit('\\x1b]999;final_req\\x07\\nDONE_REQ\\n')\n"
        "sys.exit(7)\n",
        encoding="utf-8",
    )
    ed = EmbedClient(binary, home, cols=100, rows=24)
    try:
        ed.request(
            "nvim_exec_lua",
            [
                """
                local py, gen = ...
                local buf = vim.api.nvim_get_current_buf()
                vim.bo[buf].scrollback = 500
                _G.req = { seqs = {}, done = false, exit_code = -1 }
                vim.api.nvim_create_autocmd('TermRequest', {
                  buffer = buf,
                  callback = function(ev)
                    table.insert(_G.req.seqs, {
                      seq = ev.data.sequence,
                      term = ev.data.terminator,
                    })
                  end,
                })
                vim.fn.termopen({ py, gen }, {
                  on_exit = function(_, code)
                    _G.req.exit_code = code
                    _G.req.done = true
                  end,
                })
                """,
                [sys.executable, str(gen)],
            ],
        )
        deadline = time.monotonic() + 20.0
        while time.monotonic() < deadline:
            if ed.request("nvim_exec_lua", ["return _G.req.done", []]):
                break
            time.sleep(0.03)
        else:
            raise TimeoutError("TermRequest burst job timed out")
        time.sleep(0.08)
        return ed.request(
            "nvim_exec_lua",
            [
                """
                local lines = vim.api.nvim_buf_get_lines(0, 0, -1, false)
                return {
                  seqs = _G.req.seqs,
                  exit_code = _G.req.exit_code,
                  last5 = vim.list_slice(lines, math.max(1, #lines - 4), #lines),
                }
                """,
                [],
            ],
        )
    finally:
        ed.close()


def run_mid_burst_close(binary: Path, home: Path) -> None:
    """Ensure `:bd!` and `:bw!` during an active high-rate PTY burst close cleanly."""
    home.mkdir(parents=True, exist_ok=True)
    gen = home / "gen_flood.py"
    gen.write_text(
        "import sys, time\n"
        "chunk = ('Z' * 79 + '\\n') * 512\n"
        "deadline = time.monotonic() + 10.0\n"
        "while time.monotonic() < deadline:\n"
        "    try:\n"
        "        sys.stdout.write(chunk)\n"
        "        sys.stdout.flush()\n"
        "    except BrokenPipeError:\n"
        "        break\n",
        encoding="utf-8",
    )
    ed = EmbedClient(binary, home, cols=80, rows=24)
    try:
        for close_cmd in ("bd!", "bw!"):
            ed.request(
                "nvim_exec_lua",
                [
                    """
                    local py, gen = ...
                    vim.cmd('enew')
                    _G.flood_bytes = 0
                    vim.fn.termopen({ py, gen }, {
                      on_stdout = function(_, data)
                        for _, s in ipairs(data) do
                          _G.flood_bytes = _G.flood_bytes + #s
                        end
                      end,
                    })
                    """,
                    [sys.executable, str(gen)],
                ],
            )
            deadline = time.monotonic() + 5.0
            while time.monotonic() < deadline:
                if ed.request("nvim_exec_lua", ["return _G.flood_bytes", []]) >= 65536:
                    break
                time.sleep(0.01)
            ed.request("nvim_command", [close_cmd])
            assert ed.request("nvim_eval", ["1 + 1"]) == 2
    finally:
        ed.close()


def run_typeahead_wait_no_deadlock(binary: Path, home: Path) -> dict[str, Any]:
    """Leave unconsumed typeahead via `feedkeys()`, then drain 1 MiB `:terminal` under every wait
    loop that does not serve the main event queue (`jobwait`, `vim.wait` normal + `fast_only=true`,
    `system()`, `rpcrequest()`, and `:sleep`). Must finish without hanging and match nvim 0.12.6."""
    home.mkdir(parents=True, exist_ok=True)
    gen = home / "gen1m.py"
    # 13,108 lines * 80 bytes = ~1 MiB + sentinel line, optional marker file after flush, exit 19.
    gen.write_text(
        "import os, sys\n"
        "marker = sys.argv[1] if len(sys.argv) > 1 else None\n"
        "chunk = []\n"
        "for i in range(13108):\n"
        "    chunk.append(f'M{i:05d}:' + ('b' * 72) + '\\n')\n"
        "    if len(chunk) == 256:\n"
        "        sys.stdout.write(''.join(chunk))\n"
        "        sys.stdout.flush()\n"
        "        chunk.clear()\n"
        "if chunk:\n"
        "    sys.stdout.write(''.join(chunk))\n"
        "sys.stdout.write('DONE_1MIB_WAIT\\n')\n"
        "sys.stdout.flush()\n"
        "if marker:\n"
        "    with open(marker, 'w') as f:\n"
        "        f.write('done\\n')\n"
        "        f.flush()\n"
        "        os.fsync(f.fileno())\n"
        "sys.exit(19)\n",
        encoding="utf-8",
    )
    wait_marker = home / "wait_marker.py"
    wait_marker.write_text(
        "import os, sys, time\n"
        "path = sys.argv[1]\n"
        "deadline = time.monotonic() + 10.0\n"
        "while time.monotonic() < deadline:\n"
        "    if os.path.exists(path):\n"
        "        sys.stdout.write('OK\\n')\n"
        "        sys.stdout.flush()\n"
        "        sys.exit(0)\n"
        "    time.sleep(0.01)\n"
        "sys.stdout.write('TIMEOUT\\n')\n"
        "sys.stdout.flush()\n"
        "sys.exit(1)\n",
        encoding="utf-8",
    )
    rpc_waiter = home / "rpc_waiter.py"
    rpc_waiter.write_text(
        "import os, struct, sys, time\n"
        "def rd(f, n):\n"
        "    b = bytearray()\n"
        "    while len(b) < n:\n"
        "        c = f.read(n - len(b))\n"
        "        if not c: raise EOFError()\n"
        "        b.extend(c)\n"
        "    return bytes(b)\n"
        "def unpack(f):\n"
        "    b = rd(f, 1)[0]\n"
        "    if b <= 0x7F: return b\n"
        "    if b >= 0xE0: return b - 256\n"
        "    if 0xA0 <= b <= 0xBF: return rd(f, b & 0x1F).decode('utf-8', 'replace')\n"
        "    if 0x90 <= b <= 0x9F: return [unpack(f) for _ in range(b & 0x0F)]\n"
        "    if b == 0xC0: return None\n"
        "    if b == 0xC4: return rd(f, rd(f, 1)[0]).decode('utf-8', 'replace')\n"
        "    if b == 0xC5: return rd(f, struct.unpack('>H', rd(f, 2))[0]).decode('utf-8', 'replace')\n"
        "    if b == 0xC6: return rd(f, struct.unpack('>I', rd(f, 4))[0]).decode('utf-8', 'replace')\n"
        "    if b == 0xCC: return rd(f, 1)[0]\n"
        "    if b == 0xCD: return struct.unpack('>H', rd(f, 2))[0]\n"
        "    if b == 0xCE: return struct.unpack('>I', rd(f, 4))[0]\n"
        "    if b == 0xD9: return rd(f, rd(f, 1)[0]).decode('utf-8', 'replace')\n"
        "    if b == 0xDA: return rd(f, struct.unpack('>H', rd(f, 2))[0]).decode('utf-8', 'replace')\n"
        "    if b == 0xDB: return rd(f, struct.unpack('>I', rd(f, 4))[0]).decode('utf-8', 'replace')\n"
        "    if b == 0xDC: return [unpack(f) for _ in range(struct.unpack('>H', rd(f, 2))[0])]\n"
        "    raise ValueError(f'unsupported msgpack tag 0x{b:02x}')\n"
        "def pack_uint(n):\n"
        "    if n <= 0x7F: return bytes([n])\n"
        "    if n <= 0xFF: return bytes([0xCC, n])\n"
        "    if n <= 0xFFFF: return b'\\xcd' + struct.pack('>H', n)\n"
        "    return b'\\xce' + struct.pack('>I', n)\n"
        "def pack_str(s):\n"
        "    b = s.encode('utf-8')\n"
        "    return (bytes([0xA0 | len(b)]) if len(b) < 32 else bytes([0xD9, len(b)])) + b\n"
        "inp, out = sys.stdin.buffer, sys.stdout.buffer\n"
        "while True:\n"
        "    try: msg = unpack(inp)\n"
        "    except EOFError: break\n"
        "    if isinstance(msg, list) and len(msg) == 4 and msg[0] == 0:\n"
        "        _, mid, _, params = msg\n"
        "        path = params[0]\n"
        "        deadline = time.monotonic() + 10.0\n"
        "        res = 'TIMEOUT'\n"
        "        while time.monotonic() < deadline:\n"
        "            if os.path.exists(path):\n"
        "                res = 'OK'\n"
        "                break\n"
        "            time.sleep(0.01)\n"
        "        out.write(b'\\x94\\x01' + pack_uint(mid) + b'\\xc0' + pack_str(res))\n"
        "        out.flush()\n",
        encoding="utf-8",
    )
    ed = EmbedClient(binary, home, cols=100, rows=24)
    try:
        return ed.request(
            "nvim_exec_lua",
            [
                """
                local py, gen, wait_marker, rpc_waiter, work_dir = ...
                local function last_nonempty(buf)
                  local lines = vim.api.nvim_buf_get_lines(buf, 0, -1, false)
                  for i = #lines, 1, -1 do
                    if lines[i] ~= '' then
                      return lines[i]
                    end
                  end
                  return ''
                end
                local function finish_term(buf, job)
                  local rc = vim.fn.jobwait({ job }, 5000)[1]
                  vim.fn.feedkeys('', 'x')
                  local ok_end = vim.wait(5000, function()
                    return last_nonempty(buf) == 'DONE_1MIB_WAIT'
                  end, 10)
                  local lines = vim.api.nvim_buf_get_lines(buf, 0, -1, false)
                  local tail = vim.list_slice(lines, math.max(1, #lines - 4), #lines)
                  return rc, ok_end, tail
                end

                -- Case A: `feedkeys()` leaves typeahead, then `jobwait()` waits for a 1 MiB `:terminal`.
                vim.cmd('enew')
                local b1 = vim.api.nvim_get_current_buf()
                vim.bo[b1].scrollback = 200
                vim.fn.feedkeys('000', 'n')
                local j1 = vim.fn.termopen({ py, gen })
                local rc1 = vim.fn.jobwait({ j1 }, 15000)[1]
                vim.fn.feedkeys('', 'x')
                local end1 = vim.wait(5000, function()
                  return last_nonempty(b1) == 'DONE_1MIB_WAIT'
                end, 10)
                local lines1 = vim.api.nvim_buf_get_lines(b1, 0, -1, false)
                local tail1 = vim.list_slice(lines1, math.max(1, #lines1 - 4), #lines1)

                -- Case B: `feedkeys()` leaves typeahead, then `vim.wait()` waits until the last line is in the buffer.
                vim.cmd('enew')
                local b2 = vim.api.nvim_get_current_buf()
                vim.bo[b2].scrollback = 200
                vim.fn.feedkeys('000', 'n')
                local j2 = vim.fn.termopen({ py, gen })
                local ok2 = vim.wait(15000, function()
                  local ls = vim.api.nvim_buf_get_lines(b2, 0, -1, false)
                  for i = #ls, math.max(1, #ls - 10), -1 do
                    if ls[i] == 'DONE_1MIB_WAIT' then
                      return true
                    end
                  end
                  return false
                end, 10)
                local rc2, end2, tail2 = finish_term(b2, j2)

                -- Case C: `feedkeys()` leaves typeahead, then `vim.wait(..., fast_only = true)` waits for 1 MiB marker.
                local m3 = work_dir .. '/marker_fast_wait'
                vim.cmd('enew')
                local b3 = vim.api.nvim_get_current_buf()
                vim.bo[b3].scrollback = 200
                vim.fn.feedkeys('000', 'n')
                local j3 = vim.fn.termopen({ py, gen, m3 })
                local ok3 = vim.wait(15000, function()
                  return vim.uv.fs_stat(m3) ~= nil
                end, 10, true)
                local rc3, end3, tail3 = finish_term(b3, j3)

                -- Case D: `feedkeys()` leaves typeahead, then `system()` blocks waiting for 1 MiB marker.
                local m4 = work_dir .. '/marker_system'
                vim.cmd('enew')
                local b4 = vim.api.nvim_get_current_buf()
                vim.bo[b4].scrollback = 200
                vim.fn.feedkeys('000', 'n')
                local j4 = vim.fn.termopen({ py, gen, m4 })
                local sys_out = vim.fn.system({ py, wait_marker, m4 })
                local sys_err = vim.v.shell_error
                local rc4, end4, tail4 = finish_term(b4, j4)

                -- Case E: `feedkeys()` leaves typeahead, then `rpcrequest()` blocks waiting for 1 MiB marker.
                local m5 = work_dir .. '/marker_rpcrequest'
                local rpc_chan = vim.fn.jobstart({ py, rpc_waiter }, { rpc = true })
                vim.cmd('enew')
                local b5 = vim.api.nvim_get_current_buf()
                vim.bo[b5].scrollback = 200
                vim.fn.feedkeys('000', 'n')
                local j5 = vim.fn.termopen({ py, gen, m5 })
                local rpc_res = vim.fn.rpcrequest(rpc_chan, 'wait_marker', m5)
                vim.fn.jobstop(rpc_chan)
                local rc5, end5, tail5 = finish_term(b5, j5)

                -- Case F: `feedkeys()` leaves typeahead, then `:sleep` drains the 1 MiB `:terminal`.
                local m6 = work_dir .. '/marker_sleep'
                vim.cmd('enew')
                local b6 = vim.api.nvim_get_current_buf()
                vim.bo[b6].scrollback = 200
                vim.fn.feedkeys('000', 'n')
                local j6 = vim.fn.termopen({ py, gen, m6 })
                local sleep_ok = false
                for _ = 1, 100 do
                  if vim.uv.fs_stat(m6) ~= nil then
                    sleep_ok = true
                    break
                  end
                  vim.cmd('sleep 100m')
                end
                sleep_ok = sleep_ok or (vim.uv.fs_stat(m6) ~= nil)
                local rc6, end6, tail6 = finish_term(b6, j6)

                return {
                  rc1 = rc1, end1 = end1, tail1 = tail1,
                  ok2 = ok2, rc2 = rc2, end2 = end2, tail2 = tail2,
                  ok3 = ok3, rc3 = rc3, end3 = end3, tail3 = tail3,
                  sys_out = sys_out, sys_err = sys_err, rc4 = rc4, end4 = end4, tail4 = tail4,
                  rpc_res = rpc_res, rc5 = rc5, end5 = end5, tail5 = tail5,
                  sleep_ok = sleep_ok, rc6 = rc6, end6 = end6, tail6 = tail6,
                }
                """,
                [sys.executable, str(gen), str(wait_marker), str(rpc_waiter), str(home)],
            ],
            timeout=60.0,
        )
    finally:
        ed.close()


def run_hit_enter_wait_no_deadlock(binary: Path, home: Path) -> dict[str, Any]:
    """While sitting at a HIT-ENTER prompt (`wait_return` serves only `resize_events`, not
    `main_events`), a 2 MiB `:terminal` burst must still drain completely and create its disk
    marker before `<CR>` is sent."""
    home.mkdir(parents=True, exist_ok=True)
    gen = home / "gen2m.py"
    marker = home / "marker_hit_enter"
    # 26,216 lines * 80 bytes = ~2 MiB (>4 ms budget across multiple turns), then write marker, exit 19.
    gen.write_text(
        "import os, sys\n"
        "marker = sys.argv[1]\n"
        "chunk = []\n"
        "for i in range(26216):\n"
        "    chunk.append(f'H{i:05d}:' + ('c' * 72) + '\\n')\n"
        "    if len(chunk) == 256:\n"
        "        sys.stdout.write(''.join(chunk))\n"
        "        sys.stdout.flush()\n"
        "        chunk.clear()\n"
        "if chunk:\n"
        "    sys.stdout.write(''.join(chunk))\n"
        "sys.stdout.write('DONE_2MIB_HIT_ENTER\\n')\n"
        "sys.stdout.flush()\n"
        "with open(marker, 'w') as f:\n"
        "    f.write('done\\n')\n"
        "    f.flush()\n"
        "    os.fsync(f.fileno())\n"
        "sys.exit(19)\n",
        encoding="utf-8",
    )
    ed = EmbedClient(binary, home, cols=100, rows=24)
    try:
        ed.request(
            "nvim_exec_lua",
            [
                """
                local py, gen, marker = ...
                vim.o.cmdheight = 1
                _G.he_buf = vim.api.nvim_create_buf(true, false)
                _G.start_he_term = function()
                  vim.api.nvim_set_current_buf(_G.he_buf)
                  vim.bo[_G.he_buf].scrollback = 200
                  vim.fn.termopen({ py, gen, marker })
                end
                """,
                [sys.executable, str(gen), str(marker)],
            ],
        )
        # Start the 2 MiB `:terminal` and immediately enter a HIT-ENTER prompt via multiline `:echo`.
        ed.notify("nvim_input", [':exe "lua _G.start_he_term()" | echo "H1\\nH2\\nH3\\nH4"<CR>'])
        deadline = time.monotonic() + 5.0
        mode_in = ""
        while time.monotonic() < deadline:
            mode_in = ed.request("nvim_get_mode", [])["mode"]
            if mode_in == "r":
                break
            time.sleep(0.01)
        assert mode_in == "r", f"expected HIT-ENTER mode 'r', got {mode_in!r}"

        # Wait for the 2 MiB `:terminal` to finish and create the marker WITHOUT dismissing HIT-ENTER.
        deadline = time.monotonic() + 12.0
        saw_marker = False
        while time.monotonic() < deadline:
            if marker.exists():
                saw_marker = True
                break
            time.sleep(0.01)
        mode_after_marker = ed.request("nvim_get_mode", [])["mode"]

        # Now dismiss the HIT-ENTER prompt and check final terminal output and exit status.
        ed.notify("nvim_input", ["<CR>"])
        deadline = time.monotonic() + 5.0
        mode_done = ""
        while time.monotonic() < deadline:
            mode_done = ed.request("nvim_get_mode", [])["mode"]
            if mode_done == "nt":
                break
            time.sleep(0.01)
        res = ed.request(
            "nvim_exec_lua",
            [
                """
                local b = _G.he_buf
                local function last_nonempty(buf)
                  local lines = vim.api.nvim_buf_get_lines(buf, 0, -1, false)
                  for i = #lines, 1, -1 do
                    if lines[i] ~= '' then return lines[i] end
                  end
                  return ''
                end
                local end_ok = vim.wait(5000, function()
                  return last_nonempty(b) == 'DONE_2MIB_HIT_ENTER'
                end, 10)
                local lines = vim.api.nvim_buf_get_lines(b, 0, -1, false)
                local tail = vim.list_slice(lines, math.max(1, #lines - 4), #lines)
                return { end_ok = end_ok, tail = tail }
                """,
                [],
            ],
            timeout=15.0,
        )
        return {
            "mode_in": mode_in,
            "saw_marker": saw_marker,
            "mode_after_marker": mode_after_marker,
            "mode_done": mode_done,
            "end_ok": res["end_ok"],
            "tail": res["tail"],
        }
    finally:
        ed.close()


def run_events_and_explicit(binary: Path, home: Path) -> dict[str, Any]:
    """What rapid events, `:redraw`, `nvim__redraw`, `vim.wait`, and keys leave on the screen."""
    ed = EmbedClient(binary, home, cols=80, rows=24)
    try:
        ed.request(
            "nvim_exec_lua",
            [
                """
                vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'init-0', 'line-2', 'line-3', 'line-4' })
                vim.cmd('redraw!')
                """,
                [],
            ],
        )
        time.sleep(0.05)

        with ed.cond:
            ed.flush_count = 0
        ed.request(
            "nvim_exec_lua",
            [
                """
                _G.rc_done = false
                local n = 0
                local t = vim.uv.new_timer()
                t:start(1, 1, vim.schedule_wrap(function()
                  n = n + 1
                  vim.api.nvim_buf_set_lines(0, 0, 1, false, { ('burst-%02d'):format(n) })
                  if n >= 20 then
                    t:stop()
                    t:close()
                    _G.rc_done = true
                  end
                end))
                """,
                [],
            ],
        )
        ed.wait_until(lambda: "burst-20" in ed.row_text(0) and not ed.dirty, timeout=5.0)
        time.sleep(0.04)

        ed.request(
            "nvim_exec_lua",
            [
                """
                vim.api.nvim_buf_set_lines(0, 0, 1, false, { 'explicit-redraw' })
                vim.cmd('redraw')
                """,
                [],
            ],
        )
        ed.wait_until(lambda: "explicit-redraw" in ed.row_text(0) and not ed.dirty, timeout=3.0)
        line_after_redraw = ed.row_text(0)

        ed.request(
            "nvim_exec_lua",
            [
                """
                vim.api.nvim_buf_set_lines(0, 0, 1, false, { 'api-redraw' })
                vim.api.nvim__redraw({ valid = false, flush = true })
                """,
                [],
            ],
        )
        ed.wait_until(lambda: "api-redraw" in ed.row_text(0) and not ed.dirty, timeout=3.0)
        line_after_api_redraw = ed.row_text(0)

        wait_res = ed.request(
            "nvim_exec_lua",
            [
                """
                vim.api.nvim_buf_set_lines(0, 0, 1, false, { 'before-wait' })
                local flag = false
                vim.defer_fn(function() flag = true end, 15)
                local ok = vim.wait(1000, function() return flag end, 5)
                return { ok = ok, line = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1] }
                """,
                [],
            ],
        )

        ed.request("nvim_win_set_cursor", [0, [1, 0]])
        ed.wait_until(lambda: ed.cursor[0] == 0 and not ed.dirty, timeout=3.0)
        t0 = time.monotonic()
        ed.notify("nvim_input", ["j"])
        t1 = ed.wait_until(lambda: ed.cursor[0] == 1 and not ed.dirty, timeout=3.0)
        key_ms = (t1 - t0) * 1000.0
        assert key_ms < 50.0, f"{binary}: a key took {key_ms:.2f} ms"

        return {
            "line_after_redraw": line_after_redraw,
            "line_after_api_redraw": line_after_api_redraw,
            "wait_res": wait_res,
            "cursor_after_key": ed.cursor,
            "key_ms": key_ms,
        }
    finally:
        ed.close()


def main() -> int:
    if len(sys.argv) < 2:
        print("usage: terminal_throttle_parity.py <rvim> [v050_rvim]", file=sys.stderr)
        return 2
    rvim = Path(sys.argv[1]).resolve()
    v050 = Path(sys.argv[2]).resolve() if len(sys.argv) >= 3 else None
    oracle = oracle_path()

    editors: list[tuple[str, Path]] = []
    if v050 is not None:
        editors.append(("v0.5.0", v050))
    editors.extend([("rvim", rvim), ("nvim-0.12.6", oracle)])

    with tempfile.TemporaryDirectory(prefix="t13-redraw-") as tmp:
        root = Path(tmp)
        gen = root / "gen10m.py"
        write_gen10m(gen)

        # 1. Alternating turns: 10 MiB flood throughput (pure) + idle & flood key-to-echo latency.
        mb_runs: dict[str, list[float]] = {label: [] for label, _ in editors}
        idle_runs: dict[str, list[float]] = {label: [] for label, _ in editors}
        flood_runs: dict[str, list[float]] = {label: [] for label, _ in editors}
        parity_10m: dict[str, dict[str, Any]] = {}

        for r in range(BENCH_ROUNDS):
            for label, binary in editors:
                tp = run_10mib_throughput_and_parity(binary, root / f"tp-{label}-{r}", gen, verify_order=(r == 0))
                mb_runs[label].append(tp["mb_s"])
                if r == 0:
                    parity_10m[label] = tp
                idle_ms, flood_ms = run_key_to_echo(binary, root / f"lat-{label}-{r}", gen)
                idle_runs[label].extend(idle_ms)
                flood_runs[label].extend(flood_ms)

        summary_mb: dict[str, float] = {}
        for label, _ in editors:
            med_mb = statistics.median(mb_runs[label])
            summary_mb[label] = med_mb
            i50, i99, iworst = stats_ms(idle_runs[label])
            if flood_runs[label]:
                f50, f99, fworst = stats_ms(flood_runs[label])
                flood_str = f"{f50:6.2f}/{f99:6.2f}/{fworst:6.2f} ms (n={len(flood_runs[label])})"
            else:
                flood_str = "no-samples"
            print(
                f"{label:<11} 10MiB: {med_mb:7.2f} MB/s | "
                f"idle p50/p99/worst: {i50:5.2f}/{i99:5.2f}/{iworst:5.2f} ms | "
                f"flood p50/p99/worst: {flood_str}",
                flush=True,
            )

        rvi_10m = parity_10m["rvim"]
        off_10m = parity_10m["nvim-0.12.6"]
        for key in (
            "exit_code",
            "termclose_status",
            "eof_before_exit",
            "expected_idx",
            "order_errors",
            "saw_done",
            "tail",
        ):
            assert rvi_10m[key] == off_10m[key], (
                f"10 MiB terminal mismatch on {key}:\n  rvim={rvi_10m[key]!r}\n  nvim={off_10m[key]!r}"
            )
        assert rvi_10m["exit_code"] == 42
        assert rvi_10m["termclose_status"] == 42
        assert rvi_10m["eof_before_exit"] is True
        assert rvi_10m["expected_idx"] == 131072
        assert rvi_10m["order_errors"] == 0
        assert rvi_10m["saw_done"] is True

        assert len(flood_runs["rvim"]) >= 3, f"expected >= 3 flood key-to-echo samples, got {flood_runs['rvim']}"
        rvi_f50, _, _ = stats_ms(flood_runs["rvim"])
        assert rvi_f50 < 16.0, f"rvim flood key-to-echo p50={rvi_f50:.2f} ms >= 16 ms"

        if v050 is not None:
            min_allowed = summary_mb["v0.5.0"] * 0.95
            assert summary_mb["rvim"] >= min_allowed, (
                f"10 MiB flood throughput >5% slower than v0.5.0: "
                f"rvim={summary_mb['rvim']:.2f} MB/s < 0.95 * v0.5.0={min_allowed:.2f} MB/s"
            )

        # 2. TermRequest parity across throttle boundaries.
        rvi_req = run_termrequest_burst(rvim, root / "rvi-req")
        off_req = run_termrequest_burst(oracle, root / "off-req")
        assert rvi_req == off_req, f"TermRequest parity mismatch:\n  rvim={rvi_req!r}\n  nvim={off_req!r}"
        assert len(rvi_req["seqs"]) == 3

        # 3. Mid-burst `:bd!` and `:bw!`.
        run_mid_burst_close(rvim, root / "rvi-close")

        # 4. Leftover typeahead + every non-main-queue wait (`jobwait`, `vim.wait`, `vim.wait`
        #    `fast_only`, `system()`, `rpcrequest()`, `:sleep`) plus HIT-ENTER prompt (no deadlock).
        rvi_wait = run_typeahead_wait_no_deadlock(rvim, root / "rvi-wait")
        off_wait = run_typeahead_wait_no_deadlock(oracle, root / "off-wait")
        for rc_key in ("rc2", "rc3", "rc4", "rc5", "rc6"):
            assert rvi_wait[rc_key] in (19, -3), f"rvim {rc_key}={rvi_wait[rc_key]!r} not in (19, -3)"
            assert off_wait[rc_key] in (19, -3), f"nvim {rc_key}={off_wait[rc_key]!r} not in (19, -3)"
            rvi_wait[rc_key] = 19
            off_wait[rc_key] = 19
        assert rvi_wait == off_wait, (
            f"typeahead wait parity mismatch:\n  rvim={rvi_wait!r}\n  nvim={off_wait!r}"
        )
        assert rvi_wait["rc1"] == 19 and rvi_wait["end1"] is True
        assert rvi_wait["ok2"] is True and rvi_wait["end2"] is True
        assert rvi_wait["ok3"] is True and rvi_wait["end3"] is True
        assert rvi_wait["sys_out"].strip() == "OK" and rvi_wait["sys_err"] == 0 and rvi_wait["end4"] is True
        assert rvi_wait["rpc_res"] == "OK" and rvi_wait["end5"] is True
        assert rvi_wait["sleep_ok"] is True and rvi_wait["end6"] is True

        rvi_he = run_hit_enter_wait_no_deadlock(rvim, root / "rvi-hit-enter")
        off_he = run_hit_enter_wait_no_deadlock(oracle, root / "off-hit-enter")
        assert rvi_he == off_he, (
            f"HIT-ENTER wait parity mismatch:\n  rvim={rvi_he!r}\n  nvim={off_he!r}"
        )
        assert rvi_he["mode_in"] == "r" and rvi_he["saw_marker"] is True
        assert rvi_he["mode_after_marker"] == "r" and rvi_he["mode_done"] == "nt"
        assert rvi_he["end_ok"] is True

        # 5. Rapid events + `:redraw` / `nvim__redraw` / `vim.wait` / key parity.
        rvi_rc = run_events_and_explicit(rvim, root / "rvi-rc")
        off_rc = run_events_and_explicit(oracle, root / "off-rc")
        for key in ("line_after_redraw", "line_after_api_redraw", "wait_res", "cursor_after_key"):
            assert rvi_rc[key] == off_rc[key], (
                f"redraw/explicit parity mismatch on {key}:\n  rvim={rvi_rc[key]!r}\n  nvim={off_rc[key]!r}"
            )

    print("terminal_throttle_parity: ok")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
