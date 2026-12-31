"""Shared pieces for the FLASH --embed benchmarks (v2).

Design rules:
- every editor runs with its own HOME/XDG tree and a symlinked frozen config;
- measurement starts only after startup work has gone quiet (minimum settle plus
  no redraw traffic for a quiet window), so deferred plugin/tree-sitter work does
  not land inside the samples;
- workload time is measured inside the editor with vim.uv.hrtime() and reported
  separately from harness sleeps, GC and RSS snapshots;
- percentiles are nearest-rank; per-run values and pooled values are both kept.
"""
import math
import os
from pathlib import Path
import re
import select
import statistics
import subprocess
import time


# ---------------------------------------------------------------------------
# Statistics (pure; unit-tested without an editor)
# ---------------------------------------------------------------------------
def percentile(values, p):
    """Nearest-rank percentile; p in (0, 100]."""
    if not values:
        raise ValueError("percentile of empty list")
    ordered = sorted(values)
    return ordered[max(0, math.ceil(len(ordered) * p / 100) - 1)]


def summarize_samples(values):
    return {f"p{p}_ms": percentile(values, p) for p in (50, 95, 99, 100)} | {"n": len(values)}


def spike_bursts(values, factor=3.0):
    """Indices of samples above factor*median, grouped into consecutive bursts.

    A burst tolerates gaps of up to 2 samples so that alternating cursor/replace
    sampling does not split one background stall into many bursts.
    """
    if not values:
        return []
    limit = factor * statistics.median(values)
    hits = [i for i, v in enumerate(values) if v > limit]
    bursts = []
    for i in hits:
        if bursts and i - bursts[-1][-1] <= 3:
            bursts[-1].append(i)
        else:
            bursts.append([i])
    return [{"first": b[0], "last": b[-1], "count": len(b)} for b in bursts]


def compare(nvim_values, rvi_values):
    """Median of each side and the relative difference (rvi vs nvim)."""
    n, r = statistics.median(nvim_values), statistics.median(rvi_values)
    return {"nvim": n, "rvi": r, "diff": r - n, "diff_pct": (r - n) / n * 100.0 if n else None}


def tail_regression(nvim_values, rvi_values, rel=0.20, abs_ms=1.0):
    """Regression rule used by the reports: rvi worse by >rel AND by >abs_ms."""
    c = compare(nvim_values, rvi_values)
    c["regression"] = c["diff"] > abs_ms and c["diff"] > rel * c["nvim"]
    return c


# ---------------------------------------------------------------------------
# Binary identity / code size
# ---------------------------------------------------------------------------
def resolve_binary(path: Path) -> Path:
    """Follow an exec wrapper script to the real binary.

    Handles the repository `rvi` launcher (binary="$root/...") and plain wrappers
    ending in `exec "/abs/path/nvim" "$@"`. Anything else is returned unchanged.
    """
    path = path.resolve()
    with open(path, "rb") as handle:
        if handle.read(2) != b"#!":
            return path
    text = path.read_text()
    match = re.search(r'binary="\$root/([^"]+)"', text)
    if match:
        return (path.parent / match.group(1)).resolve()
    match = re.search(r'^\s*exec\s+"?(/[^"\s]+)"?', text, re.MULTILINE)
    if match and Path(match.group(1)).exists():
        return Path(match.group(1)).resolve()
    return path


def binary_revision(binary: Path):
    """Source revision of a packaged build (build/<name>/REVISION next to bin/), if recorded."""
    marker = resolve_binary(binary).parent.parent / "REVISION"
    return marker.read_text().strip() if marker.is_file() else None


def _is_macho(path: Path) -> bool:
    with open(path, "rb") as handle:
        return handle.read(4) in (b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe")


def text_segment_bytes(binary: Path):
    """__TEXT of the binary plus every non-system dylib it links.

    Homebrew nvim links luajit/libuv/luv/tree-sitter/... dynamically while rvi
    links them statically, so comparing the main binary alone is not fair.
    """
    def segment(path):
        out = subprocess.check_output(["size", "-m", str(path)], text=True)
        match = re.search(r"Segment __TEXT: (\d+)", out)
        return int(match.group(1)) if match else 0

    binary = resolve_binary(binary)
    if not _is_macho(binary):
        return None  # unresolved wrapper script: size is unknown, never abort the run
    libs = {}
    out = subprocess.check_output(["otool", "-L", str(binary)], text=True).splitlines()[1:]
    for line in out:
        lib = line.strip().split(" (")[0]
        if lib.startswith(("/usr/lib/", "/System/")):
            continue
        real = Path(lib).resolve()
        if real.exists():
            libs[real.name] = segment(real)
    main = segment(binary)
    return {"main": main, "dylibs": libs, "total": main + sum(libs.values())}


# ---------------------------------------------------------------------------
# Editor process + msgpack-rpc UI
# ---------------------------------------------------------------------------
def isolated_env(config: Path, directory: Path) -> dict:
    env = {**os.environ, "HOME": str(directory), "NVIM_APPNAME": "nvim",
           "NVIM_LOG_FILE": str(directory / "nvim.log")}
    for key in ("CONFIG", "CACHE", "DATA", "STATE"):
        env[f"XDG_{key}_HOME"] = str(directory / key.lower())
    config_home = Path(env["XDG_CONFIG_HOME"])
    config_home.mkdir(parents=True, exist_ok=True)
    (config_home / "nvim").symlink_to(config)
    return env


def spawn(binary: Path, config: Path, project: Path, directory: Path, entry_file: str):
    cmd = [str(Path(binary).resolve()), "--embed", "-i", "NONE", "-n",
           "--cmd", "lua vim.lsp.enable=function() end", entry_file]
    return subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                            stderr=subprocess.DEVNULL, cwd=project,
                            env=isolated_env(config, directory))


class UI:
    def __init__(self, process):
        import msgpack  # lazy: the statistics above must import without msgpack

        self._packb = msgpack.packb
        self.process = process
        self.unpacker = msgpack.Unpacker(raw=False)
        self.seq = 0
        self.cursor = None
        self.match = None
        self.frame_ns = None
        self.last_redraw_ns = time.perf_counter_ns()
        self.t0_ns = time.perf_counter_ns()

    def send(self, method, args):
        self.seq += 1
        self.process.stdin.write(self._packb([0, self.seq, method, args]))
        self.process.stdin.flush()

    def _pump(self, timeout):
        fd = self.process.stdout.fileno()
        if not select.select([fd], [], [], timeout)[0]:
            return False
        chunk = os.read(fd, 65536)
        if not chunk:
            raise EOFError("editor closed its stdout")
        self.unpacker.feed(chunk)
        return True

    def _handle(self, packet):
        if packet[:2] != [2, "redraw"]:
            return
        self.last_redraw_ns = time.perf_counter_ns()
        for event, *updates in packet[2]:
            if event == "grid_cursor_goto":
                self.cursor = tuple(updates[-1])
            if self.match and event in ("grid_cursor_goto", "grid_line"):
                self._match_event(event, updates)
            if event == "flush" and self.match == "seen":
                self.frame_ns = time.perf_counter_ns()
                self.match = None

    def receive(self, timeout=10):
        while True:
            for packet in self.unpacker:
                self._handle(packet)
                return packet
            if not self._pump(timeout):
                raise TimeoutError(f"editor response timed out, expected {self.match}, last cursor {self.cursor}")

    def _match_event(self, event, updates):
        if self.match == "seen":
            return
        target, pos, char = self.match
        if target == "cursor" and event == "grid_cursor_goto" and list(pos) in updates:
            self.match = "seen"
        if target == "cell" and event == "grid_line":
            for grid, row, col, cells, *_ in updates:
                if (grid, row) != pos[:2]:
                    continue
                for cell in cells:
                    end = col + (cell[2] if len(cell) > 2 else 1)
                    if col <= pos[2] < end and cell[0] == char:
                        self.match = "seen"
                        return
                    col = end

    def response(self):
        while True:
            packet = self.receive()
            if packet[:2] == [1, self.seq]:
                if packet[2] is not None:
                    raise RuntimeError(packet[2])
                return packet[3]

    def call(self, name, *args):
        self.send(name, args)
        return self.response()

    def lua(self, code, *args):
        return self.call("nvim_exec_lua", code, list(args))

    def input(self, keys, target, pos, char=None):
        """Latency from nvim_input to the flush that shows the expected change."""
        self.match = (target, pos, char)
        self.frame_ns = None
        started = time.perf_counter_ns()
        self.send("nvim_input", [keys])
        assert self.response() == len(keys.encode())
        while self.frame_ns is None:
            self.receive()
        return (self.frame_ns - started) / 1e6, (started - self.t0_ns) / 1e6

    def settle(self, minimum_s=3.0, quiet_ms=500, limit_s=30.0):
        """Wait at least minimum_s, then until no redraw arrived for quiet_ms.

        Returns the seconds actually waited. Raises if the editor never goes quiet.
        """
        start = time.perf_counter()
        while True:
            now = time.perf_counter()
            quiet = (time.perf_counter_ns() - self.last_redraw_ns) / 1e6 >= quiet_ms
            if now - start >= minimum_s and quiet:
                return now - start
            if now - start > limit_s:
                raise TimeoutError(f"editor did not go quiet within {limit_s}s")
            for packet in self.unpacker:
                self._handle(packet)
            self._pump(0.05)

    def rss(self):
        return self.lua("return vim.uv.resident_set_memory()")


def finish(process, ui):
    """Quit and return ru_maxrss in bytes (macOS units)."""
    ui.lua("assert(vim.v.errmsg == '', vim.v.errmsg)")
    ui.send("nvim_command", ["qa!"])
    _, status, usage = os.wait4(process.pid, 0)
    process.returncode = os.waitstatus_to_exitcode(status)
    assert process.returncode == 0, f"non-zero exit: {process.returncode}"
    return usage.ru_maxrss


def paired_order(pair):
    return ["nvim", "rvi"] if pair % 2 == 0 else ["rvi", "nvim"]


def provenance(nvim: Path, rvi: Path, config: Path):
    def rev(path):
        try:
            return subprocess.check_output(["git", "-C", str(path), "rev-parse", "--short", "HEAD"],
                                           text=True, stderr=subprocess.DEVNULL).strip()
        except subprocess.CalledProcessError:
            return None

    def version(binary):
        return subprocess.check_output([str(binary), "--version"], text=True).splitlines()[0]

    rvi_bin = resolve_binary(rvi)
    return {
        "nvim": {"path": str(nvim.resolve()), "version": version(nvim), "text": text_segment_bytes(nvim)},
        "rvi": {"path": str(rvi_bin), "version": version(rvi_bin), "text": text_segment_bytes(rvi_bin),
                "binary_rev": binary_revision(rvi),  # use this for README "Measured on"
                "launcher_repo_head": rev(rvi.resolve().parent)},
        "config": {"path": str(config.resolve()), "rev": rev(config.resolve())},
        "machine": subprocess.check_output(["sysctl", "-n", "hw.model"], text=True).strip(),
        "date": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
    }
