#!/usr/bin/env python3
# mode: engine-independent core path; bare --clean (default startup mode) as users run it
"""RED-first regression for RS-160 (rvi<->rvi `grid_line` ASCII runs).

An `--embed` client attaches with and without the rvi-only `rvi_ascii_runs` UI
option and rebuilds the grid from `grid_line` events:
1. Parity: with runs on, the grid (text and attr ids) equals the grid without runs,
   and its text equals official `nvim` on PATH. The screen mixes highlight groups,
   multibyte and double-width text, tabs, trailing spaces, long ASCII lines (runs
   longer than one element) and repeated cells.
2. Wire cost: a full 200x60 `<C-l>` repaint sends at most 70% of the redraw bytes.
3. Foreign UIs: without the option, no `[text, attr, 0]` run with text >= 2 bytes
   is ever sent (upstream wire format).
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from defaults_harness import merged_runtime, resolve_binary  # noqa: E402
from embed_input_flush_parity import StreamUnpacker, mp_pack  # noqa: E402
from _editor_env import editor_env, oracle_path

ROWS, COLS = 60, 200
BYTE_RATIO_MAX = 0.70

SETUP = r"""
set number nowrap list listchars=tab:>-,trail:~ laststatus=2 noruler noshowcmd
syntax on
hi RviA ctermfg=1 guifg=#ff0000
hi RviB ctermfg=2 guifg=#00ff00 gui=bold cterm=bold
call matchadd('RviA', 'alpha')
call matchadd('RviB', '\d\+')
let s:lines = []
for i in range(1, 80)
  call add(s:lines, printf('%03d alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi rho sigma tau upsilon phi chi psi omega %d', i, i * 7))
  call add(s:lines, "\tcafé naïve 漢字テキスト mixed ASCII after wide " . repeat('=', i % 40) . '   ')
  call add(s:lines, repeat('x', 150) . ' tail')
endfor
call setline(1, s:lines)
"""


class Session:
    def __init__(self, binary: str, env: dict[str, str]):
        self.proc = subprocess.Popen(
            [binary, "--embed", "--clean", "-n", "-i", "NONE"],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
            env=env, bufsize=0,
        )
        self.lock = threading.Condition()
        self.bytes = 0
        self.msgid = 0
        self.replies: dict[int, Any] = {}
        self.batches: list[Any] = []
        self.flushes = 0
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self) -> None:
        session = self

        class Counting:
            def read(self, n: int) -> bytes:
                chunk = session.proc.stdout.read(n)
                with session.lock:
                    session.bytes += len(chunk)
                return chunk

        up = StreamUnpacker(Counting())
        while True:
            try:
                msg = up.unpack()
            except (EOFError, ValueError):
                return
            with self.lock:
                if msg[0] == 1:
                    self.replies[msg[1]] = (msg[2], msg[3])
                elif msg[0] == 2 and msg[1] == "redraw":
                    self.batches.append(msg[2])
                    if any(ev and ev[0] == "flush" for ev in msg[2]):
                        self.flushes += 1
                self.lock.notify_all()

    def request(self, method: str, params: list[Any], limit: float = 20) -> Any:
        with self.lock:
            self.msgid += 1
            mid = self.msgid
        self.proc.stdin.write(mp_pack([0, mid, method, params]))
        deadline = time.monotonic() + limit
        with self.lock:
            while mid not in self.replies:
                if not self.lock.wait(max(0.0, deadline - time.monotonic())):
                    raise TimeoutError(method)
            err, res = self.replies.pop(mid)
        if err is not None:
            raise RuntimeError(f"{method}: {err}")
        return res

    def settle(self) -> None:
        """Wait until a flush arrived and no redraw came for 300 ms."""
        deadline = time.monotonic() + 20
        last = -1
        while time.monotonic() < deadline:
            time.sleep(0.3)
            with self.lock:
                count = len(self.batches)
            if count == last and self.flushes > 0:
                return
            last = count
        raise TimeoutError("redraw did not settle")

    def close(self) -> None:
        try:
            self.proc.stdin.write(mp_pack([2, "nvim_command", ["qa!"]]))
        except BrokenPipeError:
            pass
        try:
            self.proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.proc.kill()


def apply(batches: list[Any], runs: list[int]) -> list[list[tuple[str, int]]]:
    grid = [[(" ", 0)] * COLS for _ in range(ROWS)]
    for batch in batches:
        for event in batch:
            name, calls = event[0], event[1:]
            if name == "grid_resize":
                continue
            if name == "grid_clear":
                grid = [[(" ", 0)] * COLS for _ in range(ROWS)]
            elif name == "grid_scroll":
                for _, top, bot, left, right, rows, _cols in calls:
                    src = [row[:] for row in grid]
                    for r in range(top, bot):
                        s = r + rows
                        if top <= s < bot:
                            grid[r][left:right] = src[s][left:right]
            elif name == "grid_line":
                for _, row, col, cells, _wrap in calls:
                    attr = 0
                    for cell in cells:
                        text = cell[0]
                        if len(cell) >= 2:
                            attr = cell[1]
                        repeat = cell[2] if len(cell) >= 3 else 1
                        if repeat == 0 and len(text) >= 2:
                            runs[0] += 1
                            for ch in text:
                                grid[row][col] = (ch, attr)
                                col += 1
                            continue
                        for _ in range(repeat):
                            grid[row][col] = (text, attr)
                            col += 1
    return grid


def capture(binary: str, env: dict[str, str], options: dict[str, Any], script: Path):
    session = Session(binary, env)
    try:
        session.request("nvim_ui_attach", [COLS, ROWS, dict({"ext_linegrid": True, "rgb": True}, **options)])
        session.request("nvim_command", [f"source {script}"])
        session.settle()
        with session.lock:
            start_bytes, start_batch = session.bytes, len(session.batches)
        session.request("nvim_input", ["<C-l>"])
        session.settle()
        with session.lock:
            redraw_bytes = session.bytes - start_bytes
            batches = list(session.batches)
        runs = [0]
        grid = apply(batches, runs)
        redraw_runs = [0]
        apply(batches[start_batch:], redraw_runs)
        return grid, redraw_bytes, redraw_runs[0]
    finally:
        session.close()


def text_of(grid) -> list[str]:
    return ["".join(ch for ch, _ in row) for row in grid]


def main() -> int:
    binary = str(resolve_binary(sys.argv))
    failures: list[str] = []
    with tempfile.TemporaryDirectory(prefix="rs160-") as tmp:
        env = editor_env(binary, VIMRUNTIME=str(merged_runtime(Path(tmp))))
        script = Path(tmp) / "setup.vim"
        script.write_text(SETUP, encoding="utf-8")

        plain, plain_bytes, plain_runs = capture(binary, env, {}, script)
        try:
            runs, runs_bytes, run_count = capture(binary, env, {"rvi_ascii_runs": True}, script)
        except RuntimeError as err:
            print(f"FAIL grid_ascii_runs_regression: attach with rvi_ascii_runs: {err}")
            return 1

        if plain_runs:
            failures.append(f"upstream wire format: {plain_runs} run elements sent without the option")
        if run_count == 0:
            failures.append("rvi_ascii_runs on, but no run element was sent")
        if runs != plain:
            diff = [i for i in range(ROWS) if runs[i] != plain[i]]
            failures.append(f"grid differs with runs on, rows {diff[:5]}:\n  runs:  {text_of(runs)[diff[0]]!r}\n"
                            f"  plain: {text_of(plain)[diff[0]]!r}")
        ratio = runs_bytes / plain_bytes if plain_bytes else 1.0
        print(f"<C-l> {COLS}x{ROWS}: {plain_bytes} B -> {runs_bytes} B (ratio {ratio:.3f}, {run_count} runs)")
        if ratio > BYTE_RATIO_MAX:
            failures.append(f"redraw bytes ratio {ratio:.3f} > {BYTE_RATIO_MAX}")

        reference = oracle_path()
        if reference and Path(reference).resolve() != Path(binary).resolve():
            ref_env = editor_env(reference)
            expected, _, _ = capture(reference, ref_env, {}, script)
            if text_of(runs) != text_of(expected):
                diff = [i for i in range(ROWS) if text_of(runs)[i] != text_of(expected)[i]]
                failures.append(f"screen text differs from nvim, rows {diff[:5]}:\n"
                                f"  rvi:  {text_of(runs)[diff[0]]!r}\n  nvim: {text_of(expected)[diff[0]]!r}")

    if failures:
        print("FAIL grid_ascii_runs_regression")
        for failure in failures:
            print(" -", failure)
        return 1
    print("PASS grid_ascii_runs_regression")
    return 0


if __name__ == "__main__":
    sys.exit(main())
