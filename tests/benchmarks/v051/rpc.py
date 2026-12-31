# make-test: skip (imported by tests/benchmarks/v051/bench.py)
"""Stdlib-only msgpack-RPC --embed UI driver, isolated env, rusage, and telemetry for T-BENCH."""

from __future__ import annotations

import ctypes
import os
import queue
import re
import shutil
import struct
import subprocess
import sys
import threading
import time
from pathlib import Path
from typing import Any, Callable

TESTS_DIR = Path(__file__).resolve().parents[2]
if str(TESTS_DIR) not in sys.path:
    sys.path.insert(0, str(TESTS_DIR))

from _editor_env import editor_env  # noqa: E402

MIB = 1024 * 1024

# ---------------------------------------------------------------------------
# Pure-stdlib msgpack encode / decode
# ---------------------------------------------------------------------------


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
    elif isinstance(obj, float):
        out.append(0xCB)
        out.extend(struct.pack(">d", obj))
    elif isinstance(obj, bytes):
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
    def __init__(self, stream) -> None:
        self.stream = stream

    def _read(self, n: int) -> bytes:
        buf = bytearray()
        while len(buf) < n:
            chunk = self.stream.read(n - len(buf))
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
        raise ValueError(f"unknown msgpack tag: 0x{b:02x}")


# ---------------------------------------------------------------------------
# System telemetry: load1, free memory, macOS proc_pid_rusage physical footprint
# ---------------------------------------------------------------------------


def machine_load1() -> float:
    try:
        return round(float(os.getloadavg()[0]), 3)
    except OSError:
        return 0.0


def free_memory_mb() -> float | None:
    """Available/free system memory in MiB (macOS vm_stat or Linux /proc/meminfo)."""
    if sys.platform == "darwin":
        try:
            out = subprocess.run(
                ["vm_stat"],
                capture_output=True,
                text=True,
                timeout=3.0,
                check=True,
            ).stdout
            m_page = re.search(r"page size of (\d+) bytes", out)
            page_size = int(m_page.group(1)) if m_page else 16384
            pages = 0
            for key in ("Pages free", "Pages inactive", "Pages speculative", "Pages purgeable"):
                m = re.search(rf"{re.escape(key)}:\s+(\d+)\.", out)
                if m:
                    pages += int(m.group(1))
            return round((pages * page_size) / MIB, 1)
        except Exception:
            return None
    meminfo = Path("/proc/meminfo")
    if meminfo.is_file():
        try:
            text = meminfo.read_text(encoding="utf-8", errors="replace")
            m = re.search(r"^MemAvailable:\s+(\d+)\s+kB", text, re.MULTILINE)
            if m:
                return round(int(m.group(1)) / 1024.0, 1)
        except OSError:
            return None
    return None


class _RusageInfoV4(ctypes.Structure):
    _fields_ = [("ri_uuid", ctypes.c_uint8 * 16)] + [
        (name, ctypes.c_uint64)
        for name in (
            "ri_user_time", "ri_system_time", "ri_pkg_idle_wkups", "ri_interrupt_wkups",
            "ri_pageins", "ri_wired_size", "ri_resident_size", "ri_phys_footprint",
            "ri_proc_start_abstime", "ri_proc_exit_abstime",
            "ri_child_user_time", "ri_child_system_time", "ri_child_pkg_idle_wkups",
            "ri_child_interrupt_wkups", "ri_child_pageins", "ri_child_elapsed_abstime",
            "ri_diskio_bytesread", "ri_diskio_byteswritten",
            "ri_cpu_time_qos_default", "ri_cpu_time_qos_maintenance", "ri_cpu_time_qos_background",
            "ri_cpu_time_qos_utility", "ri_cpu_time_qos_legacy", "ri_cpu_time_qos_user_initiated",
            "ri_cpu_time_qos_user_interactive", "ri_billed_system_time", "ri_serviced_system_time",
            "ri_logical_writes", "ri_lifetime_max_phys_footprint", "ri_instructions", "ri_cycles",
            "ri_billed_energy", "ri_serviced_energy", "ri_interval_max_phys_footprint",
            "ri_runnable_time",
        )
    ]


_DARWIN_LIBC = None
if sys.platform == "darwin":
    _DARWIN_LIBC = ctypes.CDLL("/usr/lib/libSystem.B.dylib", use_errno=True)
    _DARWIN_LIBC.proc_pid_rusage.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_void_p]


def process_footprint_mib(pid: int) -> float | None:
    """Process physical footprint in MiB (macOS proc_pid_rusage, Linux /proc/<pid>/status VmRSS)."""
    if _DARWIN_LIBC is not None:
        info = _RusageInfoV4()
        if _DARWIN_LIBC.proc_pid_rusage(pid, 4, ctypes.byref(info)) == 0:
            return float(info.ri_phys_footprint) / MIB
        return None
    status = Path(f"/proc/{pid}/status")
    if status.is_file():
        try:
            text = status.read_text(encoding="utf-8", errors="replace")
            m = re.search(r"^VmRSS:\s+(\d+)\s+kB", text, re.MULTILINE)
            if m:
                return float(int(m.group(1))) / 1024.0
        except OSError:
            return None
    return None


# ---------------------------------------------------------------------------
# One-CPU enforcement (macOS DYLD_INSERT_LIBRARIES interpose, Linux taskset)
# ---------------------------------------------------------------------------

ONECPU_SRC = Path(__file__).resolve().parent / "onecpu.c"


def prepare_one_cpu(tmp_root: Path) -> tuple[list[str], dict[str, str], str]:
    """Prepare one-CPU execution wrapper for ALL editors.

    Returns `(cmd_prefix, extra_env, description)`:
    - macOS: compiles `onecpu.c` into `<tmp_root>/libonecpu.dylib` with `clang -dynamiclib`
      and sets `DYLD_INSERT_LIBRARIES`.
    - Linux: returns `cmd_prefix=["taskset", "-c", "0"]`.
    """
    if sys.platform == "darwin":
        if not ONECPU_SRC.is_file():
            raise FileNotFoundError(f"missing {ONECPU_SRC}")
        dylib = tmp_root / "libonecpu.dylib"
        subprocess.run(
            ["clang", "-dynamiclib", "-O2", "-o", str(dylib), str(ONECPU_SRC)],
            check=True,
            capture_output=True,
            text=True,
            timeout=30.0,
        )
        return [], {"DYLD_INSERT_LIBRARIES": str(dylib)}, f"macOS DYLD_INSERT_LIBRARIES={dylib.name}"
    if sys.platform.startswith("linux"):
        return ["taskset", "-c", "0"], {}, "Linux taskset -c 0"
    raise RuntimeError(f"--one-cpu is only supported on macOS and Linux (got {sys.platform})")


# ---------------------------------------------------------------------------
# Isolated environment & process cleanup
# ---------------------------------------------------------------------------


def terminate_proc(proc: subprocess.Popen, grace_s: float = 2.0) -> None:
    """End a single child process via its Popen handle only (never a process group)."""
    if proc.poll() is None:
        try:
            proc.terminate()
            proc.wait(timeout=grace_s)
        except Exception:
            try:
                proc.kill()
            except Exception:
                pass
            try:
                proc.wait(timeout=5.0)
            except Exception:
                pass
    for pipe in (proc.stdin, proc.stdout, proc.stderr):
        if pipe is not None:
            try:
                pipe.close()
            except Exception:
                pass


def build_editor_env(
    binary: Path,
    run_dir: Path,
    *,
    config_mode: str = "clean",
    user_config_src: Path | None = None,
    extra_env: dict[str, str] | None = None,
) -> dict[str, str]:
    """Isolated environment for a single editor trial (isolated HOME/XDG/TMPDIR/clipboard, no network)."""
    home = run_dir / "home"
    xdg = run_dir / "xdg"
    tmpdir = run_dir / "tmp"
    clip = run_dir / "clipboard"
    for d in (
        home,
        xdg / "config",
        xdg / "config_dirs",
        xdg / "data",
        xdg / "data_dirs",
        xdg / "state",
        xdg / "cache",
        xdg / "run",
        tmpdir,
        clip,
    ):
        d.mkdir(parents=True, exist_ok=True)

    if config_mode == "user":
        if user_config_src is None or not user_config_src.is_dir():
            raise FileNotFoundError(
                f"--config user requires a valid config directory (got {user_config_src})"
            )
        dst = xdg / "config" / "nvim"
        if not dst.exists():
            shutil.copytree(
                user_config_src,
                dst,
                symlinks=True,
                ignore=shutil.ignore_patterns(".git"),
            )

    overrides: dict[str, str] = {
        "XDG_CONFIG_HOME": str(xdg / "config"),
        "XDG_CONFIG_DIRS": str(xdg / "config_dirs"),
        "XDG_DATA_HOME": str(xdg / "data"),
        "XDG_DATA_DIRS": str(xdg / "data_dirs"),
        "XDG_STATE_HOME": str(xdg / "state"),
        "XDG_CACHE_HOME": str(xdg / "cache"),
        "XDG_RUNTIME_DIR": str(xdg / "run"),
        "TMPDIR": str(tmpdir),
        "NVIM_LOG_FILE": str(xdg / "state" / "nvim.log"),
        "NVIM_APPNAME": "nvim",
        "__RVIM_TEST_CLIPBOARD": str(clip),
        "TERM": "xterm-256color",
        "LANG": "en_US.UTF-8",
        "GIT_CONFIG_GLOBAL": "/dev/null",
        "GIT_CONFIG_NOSYSTEM": "1",
        "NO_PROXY": "*",
        "http_proxy": "http://127.0.0.1:1",
        "https_proxy": "http://127.0.0.1:1",
        "HTTP_PROXY": "http://127.0.0.1:1",
        "HTTPS_PROXY": "http://127.0.0.1:1",
    }
    if extra_env:
        overrides.update(extra_env)
    return editor_env(binary, home=home, **overrides)


# ---------------------------------------------------------------------------
# --embed UI RPC client
# ---------------------------------------------------------------------------


class EmbedEditor:
    """Drives one --embed editor with linegrid screen tracking and strict timeouts."""

    def __init__(
        self,
        binary: Path,
        run_dir: Path,
        *,
        config_mode: str = "clean",
        user_config_src: Path | None = None,
        args: list[str] | None = None,
        cwd: Path | None = None,
        cmd_prefix: list[str] | None = None,
        extra_env: dict[str, str] | None = None,
        cols: int = 120,
        rows: int = 40,
        attach_timeout: float = 20.0,
        watch_text: str | None = None,
    ) -> None:
        self.cols = cols
        self.rows = rows
        cmd = list(cmd_prefix or []) + [str(binary), "--embed", "-i", "NONE", "-n"]
        if config_mode == "clean":
            cmd.append("--clean")
        if args:
            cmd.extend(args)
        env = build_editor_env(
            binary,
            run_dir,
            config_mode=config_mode,
            user_config_src=user_config_src,
            extra_env=extra_env,
        )
        self._msgid = 0
        self._lock = threading.Lock()
        self._pending: dict[int, queue.Queue] = {}
        self.cond = threading.Condition()
        self.grid: dict[int, list[str]] = {}
        self.cursor: tuple[int, int] = (0, 0)
        self.flush_count = 0
        self.grid_version = 0
        self.dirty = False
        self.eof = False
        self.first_flush_ns: int | None = None
        self.first_painted_flush_ns: int | None = None
        self.watch_text: str | None = watch_text
        self.first_match_ns: int | None = None
        self._active_waiter: list[Any] | None = None
        self.last_flush_ns: int | None = None
        self.last_redraw_ns = time.perf_counter_ns()

        with (run_dir / "stderr.log").open("wb") as stderr_fh:
            self.t0_ns = time.perf_counter_ns()
            self.proc = subprocess.Popen(
                cmd,
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=stderr_fh,
                cwd=str(cwd) if cwd is not None else None,
                env=env,
                bufsize=0,
            )
        self._reader = threading.Thread(target=self._read_loop, daemon=True)
        self._reader.start()
        try:
            self.request(
                "nvim_ui_attach",
                [cols, rows, {"rgb": True, "ext_linegrid": True}],
                timeout=attach_timeout,
            )
        except Exception:
            self.close()
            raise

    def _read_loop(self) -> None:
        assert self.proc.stdout is not None
        up = StreamUnpacker(self.proc.stdout)
        try:
            while True:
                msg = up.unpack()
                if not isinstance(msg, list) or not msg:
                    continue
                kind = msg[0]
                if kind == 1:
                    _, mid, err, res = msg
                    with self._lock:
                        q = self._pending.pop(mid, None)
                    if q is not None:
                        q.put((err, res))
                elif kind == 2 and msg[1] == "redraw":
                    now_ns = time.perf_counter_ns()
                    with self.cond:
                        self.last_redraw_ns = now_ns
                        saw_flush = False
                        for ev in msg[2]:
                            if not isinstance(ev, list) or not ev:
                                continue
                            name = ev[0]
                            if name == "grid_line":
                                self.dirty = True
                                self.grid_version += 1
                                for call in ev[1:]:
                                    row, col_start, cells = call[1], call[2], call[3]
                                    line = self.grid.setdefault(row, [" "] * self.cols)
                                    c = col_start
                                    for cell in cells:
                                        ch = cell[0]
                                        rep = cell[2] if len(cell) >= 3 else 1
                                        for _ in range(rep):
                                            if 0 <= c < self.cols:
                                                line[c] = ch
                                            c += 1
                            elif name == "grid_scroll":
                                self.dirty = True
                                self.grid_version += 1
                                for call in ev[1:]:
                                    _, top, bot, left, right, rows_delta, _ = call
                                    if rows_delta > 0:
                                        for r in range(top, bot - rows_delta):
                                            src = self.grid.get(r + rows_delta, [" "] * self.cols)
                                            dst = self.grid.setdefault(r, [" "] * self.cols)
                                            dst[left:right] = src[left:right]
                                    elif rows_delta < 0:
                                        step = -rows_delta
                                        for r in range(bot - 1, top + step - 1, -1):
                                            src = self.grid.get(r - step, [" "] * self.cols)
                                            dst = self.grid.setdefault(r, [" "] * self.cols)
                                            dst[left:right] = src[left:right]
                            elif name == "grid_clear":
                                self.dirty = True
                                self.grid_version += 1
                                self.grid.clear()
                            elif name == "grid_cursor_goto":
                                self.dirty = True
                                for call in ev[1:]:
                                    self.cursor = (call[1], call[2])
                            elif name == "flush":
                                saw_flush = True
                                self.dirty = False
                                self.flush_count += 1
                                self.last_flush_ns = now_ns
                                if self.first_flush_ns is None:
                                    self.first_flush_ns = now_ns
                                if self.first_painted_flush_ns is None and self.grid_version > 0:
                                    self.first_painted_flush_ns = now_ns
                                if (
                                    self.watch_text is not None
                                    and self.first_match_ns is None
                                    and self.has_text(self.watch_text)
                                ):
                                    self.first_match_ns = now_ns
                                waiter = self._active_waiter
                                if waiter is not None and waiter[1] is None and waiter[2] is None:
                                    try:
                                        if waiter[0]():
                                            waiter[1] = now_ns
                                    except Exception as exc:
                                        waiter[2] = exc
                        if saw_flush:
                            self.cond.notify_all()
        except (EOFError, ValueError):  # ValueError: close() closed the pipe while this thread read
            pass
        finally:
            with self.cond:
                self.eof = True
                self.cond.notify_all()
            with self._lock:
                for q in self._pending.values():
                    q.put(("editor exited before reply", None))
                self._pending.clear()

    def request(self, method: str, params: list[Any], timeout: float = 30.0) -> Any:
        assert self.proc.stdin is not None
        with self._lock:
            self._msgid += 1
            mid = self._msgid
            q: queue.Queue = queue.Queue()
            self._pending[mid] = q
        self.proc.stdin.write(mp_pack([0, mid, method, params]))
        self.proc.stdin.flush()
        try:
            err, res = q.get(timeout=timeout)
        except queue.Empty as exc:
            raise TimeoutError(f"RPC {method} timed out after {timeout:.1f}s") from exc
        if err is not None:
            raise RuntimeError(f"RPC {method} error: {err}")
        return res

    def notify(self, method: str, params: list[Any]) -> None:
        assert self.proc.stdin is not None
        self.proc.stdin.write(mp_pack([2, method, params]))
        self.proc.stdin.flush()

    def lua(self, code: str, *args: Any, timeout: float = 30.0) -> Any:
        return self.request("nvim_exec_lua", [code, list(args)], timeout=timeout)

    def cell(self, row: int, col: int) -> str:
        line = self.grid.get(row)
        if line is None or col < 0 or col >= len(line):
            return " "
        return line[col]

    def row_text(self, row: int) -> str:
        line = self.grid.get(row)
        if line is None:
            return ""
        return "".join(line)

    def has_text(self, needle: str) -> bool:
        for row in self.grid.values():
            if needle in "".join(row):
                return True
        return False

    def wait_until(self, pred: Callable[[], bool], timeout: float = 15.0) -> int:
        deadline = time.monotonic() + timeout
        with self.cond:
            while not pred():
                if self.eof:
                    raise EOFError("editor exited while waiting for screen update")
                rem = deadline - time.monotonic()
                if rem <= 0:
                    raise TimeoutError(f"screen condition not met within {timeout:.1f}s")
                self.cond.wait(rem)
            return self.last_flush_ns or time.perf_counter_ns()

    def wait_first_screen(self, expected_text: str | None = None, timeout: float = 30.0) -> float:
        """Wait until the first painted flushed screen (with `expected_text` if set) and return ms."""
        deadline = time.monotonic() + timeout
        with self.cond:
            if expected_text is None:
                while self.first_painted_flush_ns is None:
                    if self.eof:
                        raise EOFError("editor exited while waiting for first screen")
                    rem = deadline - time.monotonic()
                    if rem <= 0:
                        raise TimeoutError(f"first painted screen not flushed within {timeout:.1f}s")
                    self.cond.wait(rem)
                return (self.first_painted_flush_ns - self.t0_ns) / 1e6
            if self.watch_text != expected_text:
                self.watch_text = expected_text
                self.first_match_ns = None
                if self.flush_count >= 1 and not self.dirty and self.has_text(expected_text):
                    self.first_match_ns = self.last_flush_ns or time.perf_counter_ns()
            while self.first_match_ns is None:
                if self.eof:
                    raise EOFError("editor exited while waiting for screen text")
                rem = deadline - time.monotonic()
                if rem <= 0:
                    raise TimeoutError(f"screen text {expected_text!r} not flushed within {timeout:.1f}s")
                self.cond.wait(rem)
            return (self.first_match_ns - self.t0_ns) / 1e6

    def settle(self, min_s: float = 0.15, quiet_ms: float = 150.0, timeout: float = 15.0) -> None:
        start = time.monotonic()
        deadline = start + timeout
        while True:
            now = time.monotonic()
            with self.cond:
                quiet = (time.perf_counter_ns() - self.last_redraw_ns) / 1e6 >= quiet_ms
                if now - start >= min_s and quiet:
                    return
                if self.eof:
                    raise EOFError("editor exited during settle")
                if now >= deadline:
                    return
                self.cond.wait(min(0.05, max(0.005, deadline - now)))

    def key_latency(self, keys: str, pred: Callable[[], bool], timeout: float = 10.0) -> float:
        """Send keys via nvim_input and measure ms until the first flushed frame matching `pred`."""
        waiter: list[Any] = [pred, None, None]
        with self.cond:
            self._active_waiter = waiter
        try:
            t0 = time.perf_counter_ns()
            self.notify("nvim_input", [keys])
            deadline = time.monotonic() + timeout
            with self.cond:
                while waiter[1] is None and waiter[2] is None:
                    if self.eof:
                        raise EOFError("editor exited while waiting for key frame")
                    rem = deadline - time.monotonic()
                    if rem <= 0:
                        raise TimeoutError(f"key {keys!r} frame not flushed within {timeout:.1f}s")
                    self.cond.wait(rem)
                if waiter[2] is not None:
                    raise waiter[2]
                t1 = waiter[1]
            return (t1 - t0) / 1e6
        finally:
            with self.cond:
                if self._active_waiter is waiter:
                    self._active_waiter = None

    def close(self) -> None:
        try:
            if self.proc.poll() is None:
                self.notify("nvim_command", ["qa!"])
        except Exception:
            pass
        try:
            self.proc.wait(timeout=3.0)
        except Exception:
            pass
        terminate_proc(self.proc, grace_s=1.0)
        if self._reader.is_alive():
            self._reader.join(timeout=1.0)
