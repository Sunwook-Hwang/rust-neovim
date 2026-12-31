#!/usr/bin/env python3
"""Single-threaded buffered `--embed` `nvim_input -> redraw/flush` edit latency benchmark.

Design notes (why this replaces the threaded `bufsize=0` scratch harness):
1. Single-threaded buffered `os.read(65536)` + `os.write()`: eliminates 1-byte `read()`
   syscalls (`bufsize=0`) and Python `threading.Condition` / GIL wakeup jitter (which
   added 150-5000 us to p99 under loadavg >= 4).
2. Explicit per-flush timestamps: `rx` emits two UI flushes on both rvi and official
   nvim (`flush1` when `r` enters replace-pending mode, `flush2` when `x` completes the
   edit). Waiting explicitly for all expected flushes (`2` for `rx`/`ry`, `1` for `j`)
   and reporting both `flush1` and `last_flush` prevents 1-flush vs 2-flush race jitter.
"""
from __future__ import annotations

import argparse
import os
import select
import statistics
import struct
import subprocess
import tempfile
import time
from pathlib import Path
from typing import Any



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


class SyncEmbed:
    """Single-threaded buffered msgpack-RPC client with per-flush timestamps."""

    def __init__(self, cmd: list[str], env: dict[str, str]):
        self.proc = subprocess.Popen(
            cmd,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            env=env,
            bufsize=0,
        )
        assert self.proc.stdout is not None and self.proc.stdin is not None
        self.fd = self.proc.stdout.fileno()
        self.in_fd = self.proc.stdin.fileno()
        self.buf = bytearray()
        self.pos = 0
        self.msgid = 0

    def _fill(self) -> None:
        chunk = os.read(self.fd, 65536)
        if not chunk:
            raise EOFError()
        self.buf.extend(chunk)

    def _read_exact(self, n: int) -> bytes:
        while len(self.buf) - self.pos < n:
            self._fill()
        out = bytes(self.buf[self.pos : self.pos + n])
        self.pos += n
        if self.pos > 32768 and self.pos == len(self.buf):
            self.buf.clear()
            self.pos = 0
        return out

    def unpack(self) -> Any:
        b0 = self._read_exact(1)[0]
        if b0 <= 0x7F:
            return b0
        if b0 >= 0xE0:
            return b0 - 256
        if 0xA0 <= b0 <= 0xBF:
            return self._read_exact(b0 & 0x1F).decode("utf-8", "replace")
        if 0x90 <= b0 <= 0x9F:
            return [self.unpack() for _ in range(b0 & 0x0F)]
        if 0x80 <= b0 <= 0x8F:
            return {self.unpack(): self.unpack() for _ in range(b0 & 0x0F)}
        if b0 == 0xC0:
            return None
        if b0 == 0xC2:
            return False
        if b0 == 0xC3:
            return True
        if b0 == 0xC4:
            return self._read_exact(self._read_exact(1)[0])
        if b0 == 0xC5:
            return self._read_exact(struct.unpack(">H", self._read_exact(2))[0])
        if b0 == 0xC6:
            return self._read_exact(struct.unpack(">I", self._read_exact(4))[0])
        if b0 in (0xC7, 0xC8, 0xC9):
            n = (
                self._read_exact(1)[0]
                if b0 == 0xC7
                else (
                    struct.unpack(">H", self._read_exact(2))[0]
                    if b0 == 0xC8
                    else struct.unpack(">I", self._read_exact(4))[0]
                )
            )
            t = struct.unpack(">b", self._read_exact(1))[0]
            return ("ext", t, self._read_exact(n))
        if b0 == 0xCA:
            return struct.unpack(">f", self._read_exact(4))[0]
        if b0 == 0xCB:
            return struct.unpack(">d", self._read_exact(8))[0]
        if b0 == 0xCC:
            return self._read_exact(1)[0]
        if b0 == 0xCD:
            return struct.unpack(">H", self._read_exact(2))[0]
        if b0 == 0xCE:
            return struct.unpack(">I", self._read_exact(4))[0]
        if b0 == 0xCF:
            return struct.unpack(">Q", self._read_exact(8))[0]
        if b0 == 0xD0:
            return struct.unpack(">b", self._read_exact(1))[0]
        if b0 == 0xD1:
            return struct.unpack(">h", self._read_exact(2))[0]
        if b0 == 0xD2:
            return struct.unpack(">i", self._read_exact(4))[0]
        if b0 == 0xD3:
            return struct.unpack(">q", self._read_exact(8))[0]
        if b0 in (0xD4, 0xD5, 0xD6, 0xD7, 0xD8):
            t = struct.unpack(">b", self._read_exact(1))[0]
            return ("ext", t, self._read_exact(1 << (b0 - 0xD4)))
        if b0 == 0xD9:
            return self._read_exact(self._read_exact(1)[0]).decode("utf-8", "replace")
        if b0 == 0xDA:
            return self._read_exact(struct.unpack(">H", self._read_exact(2))[0]).decode(
                "utf-8", "replace"
            )
        if b0 == 0xDB:
            return self._read_exact(struct.unpack(">I", self._read_exact(4))[0]).decode(
                "utf-8", "replace"
            )
        if b0 == 0xDC:
            return [self.unpack() for _ in range(struct.unpack(">H", self._read_exact(2))[0])]
        if b0 == 0xDD:
            return [self.unpack() for _ in range(struct.unpack(">I", self._read_exact(4))[0])]
        if b0 == 0xDE:
            return {
                self.unpack(): self.unpack()
                for _ in range(struct.unpack(">H", self._read_exact(2))[0])
            }
        if b0 == 0xDF:
            return {
                self.unpack(): self.unpack()
                for _ in range(struct.unpack(">I", self._read_exact(4))[0])
            }
        raise ValueError(f"unknown msgpack byte: 0x{b0:02x}")

    def request(self, method: str, params: list[Any]) -> Any:
        self.msgid += 1
        mid = self.msgid
        os.write(self.in_fd, mp_pack([0, mid, method, params]))
        while True:
            msg = self.unpack()
            if isinstance(msg, list) and msg and msg[0] == 1 and msg[1] == mid:
                if msg[2] is not None:
                    raise RuntimeError(f"RPC {method} error: {msg[2]}")
                return msg[3]

    def drain_now(self) -> None:
        while select.select([self.fd], [], [], 0)[0]:
            self._fill()
        self.buf.clear()
        self.pos = 0

    def input_and_flushes_us(self, key: str, expect_flushes: int) -> list[float]:
        payload = mp_pack([2, "nvim_input", [key]])
        t0 = time.perf_counter_ns()
        os.write(self.in_fd, payload)
        flushes: list[float] = []
        while len(flushes) < expect_flushes:
            msg = self.unpack()
            if isinstance(msg, list) and len(msg) >= 3 and msg[0] == 2 and msg[1] == "redraw":
                if any(isinstance(ev, list) and ev and ev[0] == "flush" for ev in msg[2]):
                    flushes.append((time.perf_counter_ns() - t0) / 1000.0)
        return flushes

    def close(self) -> None:
        try:
            os.write(self.in_fd, mp_pack([2, "nvim_command", ["qa!"]]))
        except OSError:
            pass
        try:
            self.proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            self.proc.wait()


def build_env(
    binary: Path,
    flash: bool,
    flash_config: Path,
) -> tuple[list[str], dict[str, str]]:
    env = {
        k: v
        for k, v in os.environ.items()
        if k not in ("NVIM", "NVIM_LISTEN_ADDRESS", "TMUX", "NVIM_APPNAME", "VIMRUNTIME")
    }
    env["TERM"] = "xterm-256color"
    if not flash:
        return [str(binary), "--embed", "-u", "NONE", "-i", "NONE", "-n"], env
    env["XDG_CONFIG_HOME"] = str(flash_config)
    env["NVIM_APPNAME"] = "nvim"
    return [str(binary), "--embed", "-i", "NONE", "-n"], env


def percentile(vals: list[float], pct: float) -> float:
    s = sorted(vals)
    return s[min(len(s) - 1, int(len(s) * pct))]


def run_bench(
    rvi_bin: Path,
    off_bin: Path,
    pre_bin: Path | None,
    trials: int,
    flash_config: Path,
    allow_high_load: bool,
) -> None:
    la0 = os.getloadavg()[0]
    if la0 > 4.0 and not allow_high_load:
        raise SystemExit(f"loadavg={la0:.2f} > 4.0; refusing judgment benchmark")
    with tempfile.TemporaryDirectory(prefix="embed_edit_sync_") as td:
        tmp = Path(td)
        big_lua = tmp / "big.lua"
        big_lua.write_text(
            "\n".join(f"local function fn_{i}(a, b) return a + b + {i} end" for i in range(1, 2001))
            + "\n",
            encoding="utf-8",
        )
        conditions = [
            ("2ms x 40 (rx/j)", 0.002, 40, False),
            ("5ms x 60 (rx-only)", 0.005, 60, True),
        ]
        bins: list[tuple[str, Path, str]] = []
        if pre_bin is not None:
            bins.append(("pre", pre_bin, "rvim"))
        bins.append(("rvi", rvi_bin, "rvim"))
        bins.append(("official", off_bin, "official"))

        for cond_label, gap_s, n_keys, rx_only in conditions:
            for profile, flash in [("bare(-u NONE)", False), ("FLASH(Lua)", True)]:
                f1_res: dict[str, list[float]] = {name: [] for name, _, _ in bins}
                last_res: dict[str, list[float]] = {name: [] for name, _, _ in bins}
                la_start = os.getloadavg()[0]
                for trial in range(trials):
                    order = bins[trial % len(bins) :] + bins[: trial % len(bins)]
                    for name, binp, mode in order:
                        cmd, env = build_env(binp, flash, flash_config)
                        ed = SyncEmbed(cmd, env)
                        try:
                            ed.request("nvim_ui_attach", [120, 40, {"ext_linegrid": True}])
                            ed.request("nvim_command", [f"edit {big_lua}"])
                            ed.request("nvim_win_set_cursor", [0, [100, 0]])
                            ed.request("nvim_command", ["redraw!"])
                            time.sleep(0.05)
                            ed.drain_now()
                            for _ in range(10):
                                ed.input_and_flushes_us("rx", 2)
                                time.sleep(gap_s)
                                ed.drain_now()
                            for k in range(n_keys):
                                if rx_only:
                                    key, nf = ("rx" if k % 2 == 0 else "ry"), 2
                                else:
                                    key, nf = ("rx", 2) if k % 2 == 0 else ("j", 1)
                                fls = ed.input_and_flushes_us(key, nf)
                                f1_res[name].append(fls[0])
                                last_res[name].append(fls[-1])
                                time.sleep(gap_s)
                                ed.drain_now()
                        finally:
                            ed.close()
                la_end = os.getloadavg()[0]
                for metric, table in [("flush1", f1_res), ("last_flush", last_res)]:
                    mr, p99r = statistics.median(table["rvi"]), percentile(table["rvi"], 0.99)
                    mo, p99o = statistics.median(table["official"]), percentile(
                        table["official"], 0.99
                    )
                    extra = ""
                    if pre_bin is not None:
                        mp, p99p = statistics.median(table["pre"]), percentile(table["pre"], 0.99)
                        extra = f"pre={mp:6.1f}us(p99={p99p:6.1f}) "
                    print(
                        f"[{cond_label:18s} | {profile:19s} | {metric:10s}] "
                        f"load={la_start:.2f}->{la_end:.2f} | {extra}"
                        f"rvi={mr:6.1f}us(p99={p99r:6.1f}) off={mo:6.1f}us(p99={p99o:6.1f}) | "
                        f"p50={mr/mo:.3f}x p99={p99r/p99o:.3f}x"
                    )


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--rvi", type=Path, required=True, help="rvi/reovim binary to measure")
    ap.add_argument("--pre", type=Path, default=None, help="optional baseline rvi binary")
    ap.add_argument("--official", type=Path, default=Path("/opt/homebrew/bin/nvim"))
    ap.add_argument("--trials", type=int, default=6)
    ap.add_argument("--flash-config", type=Path, default=Path.home() / ".config")
    ap.add_argument("--allow-high-load", action="store_true")
    args = ap.parse_args()
    run_bench(
        args.rvi,
        args.official,
        args.pre,
        args.trials,
        args.flash_config,
        args.allow_high_load,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
