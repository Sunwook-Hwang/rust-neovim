#!/usr/bin/env python3
# make-test: skip (A/B latency benchmark; needs two binaries and the meas-lock)
"""RS-141 A/B: key->flush latency of cursor motions on long lines via nvim_input.

usage: tests/benchmarks/getvcol_rs141_ab.py <repo> <base-bin> <pr-bin> [pairs] [keys]
"""
import json
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

repo = Path(sys.argv[1])
sys.path.insert(0, str(repo / "tests/benchmarks/flash-release"))
from harness import UI  # noqa: E402

BASE, PR = sys.argv[2], sys.argv[3]
PAIRS = int(sys.argv[4]) if len(sys.argv) > 4 else 7
KEYS = int(sys.argv[5]) if len(sys.argv) > 5 else 120

MIXED = "abcdef0123456789\\txyz한글e\\u{0301} "
SCEN = {
    # name: (lua setup, start byte col, key pair cycled)
    "mixed40k_nowrap_hl": (f"vim.wo.wrap=false; vim.api.nvim_buf_set_lines(0,0,-1,false,{{string.rep('{MIXED}',1400)}})", 20000, ["l", "h"]),
    "mixed40k_nowrap_w": (f"vim.wo.wrap=false; vim.api.nvim_buf_set_lines(0,0,-1,false,{{string.rep('{MIXED}',1400)}})", 20000, ["w", "b"]),
    "ascii40k_nowrap_hl": ("vim.wo.wrap=false; vim.api.nvim_buf_set_lines(0,0,-1,false,{string.rep('abcdefgh ',4500)})", 30000, ["l", "h"]),
    "mixed3k_wrap_hl": (f"vim.wo.wrap=true; vim.api.nvim_buf_set_lines(0,0,-1,false,{{string.rep('{MIXED}',100)}})", 2800, ["l", "h"]),
    "short_ascii_hl": ("vim.wo.wrap=true; vim.api.nvim_buf_set_lines(0,0,-1,false,{string.rep('abcdefgh ',8)})", 40, ["l", "h"]),
}


class FlushUI(UI):
    """Frame = first flush after a grid_cursor_goto that moved the cursor away from `match`."""

    def _handle(self, packet):
        if packet[:2] == [2, "redraw"]:
            self.last_redraw_ns = time.perf_counter_ns()
            for event, *updates in packet[2]:
                if event == "grid_cursor_goto":
                    self.cursor = tuple(updates[-1])
                    if self.match and self.match != "seen" and self.cursor != self.match:
                        self.match = "seen"
                if event == "flush" and self.match == "seen":
                    self.frame_ns = time.perf_counter_ns()
                    self.match = None


def trial(binary, setup, col, keys):
    with tempfile.TemporaryDirectory() as d:
        env = {"HOME": d, "XDG_CONFIG_HOME": d + "/c", "XDG_STATE_HOME": d + "/s", "XDG_DATA_HOME": d + "/d",
               "XDG_CACHE_HOME": d + "/k", "PATH": "/usr/bin:/bin:/opt/homebrew/bin"}
        p = subprocess.Popen([binary, "--clean", "--embed", "-i", "NONE", "-n"], stdin=subprocess.PIPE,
                             stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=env, cwd=d)
        try:
            ui = FlushUI(p)
            ui.call("nvim_ui_attach", 120, 40, {"rgb": True, "ext_linegrid": True})
            ui.lua(setup + f"; vim.api.nvim_win_set_cursor(0,{{1,{col}}})")
            ui.settle(0.5, quiet_ms=200)
            out = []
            for i in range(KEYS + 10):
                ui.match, ui.frame_ns = ui.cursor, None
                t = time.perf_counter_ns()
                ui.send("nvim_input", [keys[i % 2]])
                ui.response()
                while ui.frame_ns is None:
                    ui.receive()
                ms = (ui.frame_ns - t) / 1e6
                if i >= 10:
                    out.append(ms)
            return out
        finally:
            p.kill()
            p.wait()


def pct(v, q):
    v = sorted(v)
    return v[min(len(v) - 1, int(round(q * (len(v) - 1))))]


res = {}
import os
ONLY = os.environ.get('ONLY')
for name, (setup, col, keys) in SCEN.items():
    if ONLY and name not in ONLY.split(','):
        continue
    rows = {"base": [], "pr": []}
    for i in range(PAIRS):
        order = [("base", BASE), ("pr", PR)] if i % 2 == 0 else [("pr", PR), ("base", BASE)]
        for tag, b in order:
            s = trial(b, setup, col, keys)
            rows[tag].append((statistics.median(s), pct(s, 0.99)))
    r = {}
    for tag in rows:
        r[tag] = {"p50": statistics.median(x[0] for x in rows[tag]), "p99": statistics.median(x[1] for x in rows[tag])}
    r["ratio_p50"] = r["pr"]["p50"] / r["base"]["p50"]
    r["ratio_p99"] = r["pr"]["p99"] / r["base"]["p99"]
    res[name] = r
    print(f"{name:22s} base p50={r['base']['p50']:.3f} p99={r['base']['p99']:.3f}  pr p50={r['pr']['p50']:.3f} "
          f"p99={r['pr']['p99']:.3f}  ratio p50={r['ratio_p50']:.3f} p99={r['ratio_p99']:.3f}", flush=True)
print("JSON:" + json.dumps(res))
