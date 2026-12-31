# make-test: skip (imported by tests/benchmarks/v051/bench.py)
"""Fixture generation and all 19 benchmark rows for v0.5.1 T-BENCH."""

from __future__ import annotations

import os
import subprocess
import sys
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Callable

from rpc import EmbedEditor, MIB, process_footprint_mib, terminate_proc
from stats import BUSY_KEY_P99_LIMIT_MS, MIN_SAMPLE_MS, TARGET_BATCH_MS, percentile

HERE = Path(__file__).resolve().parent
FAKE_LSP = HERE / "fake_lsp.py"

# 40 characters for Insert-mode typing: avoids 'j' (jk maps) and ', . ; <' (undo-break maps).
TYPED_40 = "ocal alpha = beta + gamma * delta - epsi"
assert len(TYPED_40) == 40


@dataclass(frozen=True)
class RowSpec:
    name: str
    unit: str
    is_key_row: bool
    p99_limit_ms: float | None
    est_clean_s: float
    est_user_s: float
    description: str
    runner: Callable[["RunContext", Path, Path], dict[str, Any]]


@dataclass
class RunContext:
    fixtures: "Fixtures"
    config_mode: str
    user_config_src: Path | None
    cmd_prefix: list[str]
    extra_env: dict[str, str]
LSP_ROUNDS = 5  # measured rounds of the completion row, after one that does not count


class Fixtures:
    """Lazily constructed benchmark fixtures inside a run-local temporary directory."""

    def __init__(self, root: Path) -> None:
        self.root = root
        self.root.mkdir(parents=True, exist_ok=True)
        self._file_2k: Path | None = None
        self._file_20k: Path | None = None
        self._file_20k_txt: Path | None = None
        self._logs: dict[int, Path] = {}
        self._file_300k: Path | None = None
        self._qf_dir: Path | None = None
        self._worktrees_repo: Path | None = None
        self._gen_10mib: Path | None = None
        self._gen_endless: Path | None = None
        self._file_rewriter: Path | None = None

    def file_2k(self) -> Path:
        if self._file_2k is None:
            p = self.root / "file_2k.lua"
            lines = [
                f'local bench_line_{i:06d} = "value_{i} alpha_beta_gamma" .. tostring({i})\n'
                for i in range(1, 2001)
            ]
            p.write_text("".join(lines), encoding="utf-8")
            self._file_2k = p
        return self._file_2k

    def file_20k(self) -> Path:
        if self._file_20k is None:
            p = self.root / "file_20k.lua"
            lines = [
                f'local bench_line_{i:06d} = "value_{i} alpha_beta_gamma" .. tostring({i})\n'
                for i in range(1, 20001)
            ]
            p.write_text("".join(lines), encoding="utf-8")
            self._file_20k = p
        return self._file_20k

    def file_20k_txt(self) -> Path:
        if self._file_20k_txt is None:
            p = self.root / "file_20k.txt"
            lines = [
                f"plain_line_{i:06d}: worker[{i % 97}] status=200 payload=alpha_beta_gamma_{i}\n"
                for i in range(1, 20001)
            ]
            p.write_text("".join(lines), encoding="utf-8")
            self._file_20k_txt = p
        return self._file_20k_txt

    def log_mb(self, mb: int) -> Path:
        if mb not in self._logs:
            p = self.root / f"log_{mb}mb.txt"
            target = mb * MIB
            written = 0
            idx = 0
            chunk: list[str] = []
            with p.open("w", encoding="utf-8") as fh:
                while written < target:
                    line = (
                        f"2026-12-31T00:{idx % 60:02d}:07.{idx % 1000:03d} INFO "
                        f"worker[{idx % 97}] req={(idx * 7919) % 1000003} "
                        f"path=/api/v1/items/{idx % 5003} status=200 took={idx % 311}ms\n"
                    )
                    chunk.append(line)
                    written += len(line)
                    idx += 1
                    if len(chunk) >= 4096:
                        fh.write("".join(chunk))
                        chunk.clear()
                if chunk:
                    fh.write("".join(chunk))
            self._logs[mb] = p
        return self._logs[mb]

    def file_300k(self) -> Path:
        if self._file_300k is None:
            p = self.root / "file_300k.txt"
            chunk: list[str] = []
            with p.open("w", encoding="utf-8") as fh:
                for i in range(1, 300001):
                    if i % 30000 == 0:
                        line = f"row_{i:06d} NEEDLE_MATCH_TOKEN sub_target_old payload=data_{i}\n"
                    elif i % 10 == 0:
                        line = f"row_{i:06d} sub_target_old worker={i % 64} status=ok\n"
                    else:
                        line = f"row_{i:06d} steady_entry worker={i % 64} status=ok\n"
                    chunk.append(line)
                    if len(chunk) >= 10000:
                        fh.write("".join(chunk))
                        chunk.clear()
                if chunk:
                    fh.write("".join(chunk))
            self._file_300k = p
        return self._file_300k

    def qf_dir(self) -> Path:
        if self._qf_dir is None:
            d = self.root / "qf_proj"
            d.mkdir(parents=True, exist_ok=True)
            body = "".join(f"fn item_{j}() -> usize {{ {j} }}\n" for j in range(1, 61))
            for i in range(20):
                (d / f"file_{i:02d}.rs").write_text(body, encoding="utf-8")
            self._qf_dir = d
        return self._qf_dir

    def worktrees_repo(self) -> Path:
        if self._worktrees_repo is None:
            repo = self.root / "wt_repo"
            repo.mkdir(parents=True, exist_ok=True)
            (repo / "main.lua").write_text(
                'local bench_wt_main = "worktree_root"\nreturn bench_wt_main\n',
                encoding="utf-8",
            )
            (repo / ".gitignore").write_text(".worktrees/\n", encoding="utf-8")
            git_env = {
                "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
                "HOME": str(self.root / "git_home"),
                "GIT_CONFIG_GLOBAL": "/dev/null",
                "GIT_CONFIG_NOSYSTEM": "1",
            }
            (self.root / "git_home").mkdir(parents=True, exist_ok=True)
            subprocess.run(["git", "init", "-q"], cwd=repo, env=git_env, check=True, timeout=20.0)
            subprocess.run(["git", "add", "main.lua", ".gitignore"], cwd=repo, env=git_env, check=True, timeout=20.0)
            subprocess.run(
                ["git", "-c", "user.name=bench", "-c", "user.email=bench@local", "commit", "-qm", "init"],
                cwd=repo,
                env=git_env,
                check=True,
                timeout=20.0,
            )
            wt_base = repo / ".worktrees"
            wt_base.mkdir(exist_ok=True)
            for i in range(1, 11):
                subprocess.run(
                    ["git", "worktree", "add", "-q", "-b", f"wt-{i:02d}", str(wt_base / f"wt_{i:02d}")],
                    cwd=repo,
                    env=git_env,
                    check=True,
                    timeout=20.0,
                )
            self._worktrees_repo = repo
        return self._worktrees_repo

    def make_busy_files(self, run_dir: Path) -> list[Path]:
        d = run_dir / "busy_files"
        d.mkdir(parents=True, exist_ok=True)
        files: list[Path] = []
        for i in range(20):
            p = d / f"busy_{i:02d}.txt"
            p.write_text(
                "".join(f"busy_file_{i:02d} line {ln:02d} rev=0\n" for ln in range(1, 41)),
                encoding="utf-8",
            )
            files.append(p)
        return files

    def gen_10mib(self) -> Path:
        if self._gen_10mib is None:
            p = self.root / "gen_10mib.py"
            p.write_text(
                "import sys\n"
                "chunk = []\n"
                "for i in range(131072):\n"
                "    chunk.append(f'L{i:06d}:' + ('a' * 71) + '\\n')\n"
                "    if len(chunk) == 512:\n"
                "        sys.stdout.write(''.join(chunk))\n"
                "        sys.stdout.flush()\n"
                "        chunk.clear()\n"
                "sys.stdout.write('DONE_10MIB_END\\n')\n"
                "sys.stdout.flush()\n",
                encoding="utf-8",
            )
            self._gen_10mib = p
        return self._gen_10mib

    def gen_endless(self) -> Path:
        if self._gen_endless is None:
            p = self.root / "gen_endless.py"
            p.write_text(
                "import os, signal, sys, time\n"
                "signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))\n"
                "deadline = time.monotonic() + 45.0\n"
                "n = 0\n"
                "while time.monotonic() < deadline and os.getppid() != 1:\n"
                "    block = ''.join(f'T{n + i:07d}:' + ('x' * 70) + '\\n' for i in range(64))\n"
                "    n += 64\n"
                "    try:\n"
                "        sys.stdout.write(block)\n"
                "        sys.stdout.flush()\n"
                "    except (BrokenPipeError, OSError):\n"
                "        break\n"
                "    time.sleep(0.002)\n",
                encoding="utf-8",
            )
            self._gen_endless = p
        return self._gen_endless

    def file_rewriter(self) -> Path:
        if self._file_rewriter is None:
            p = self.root / "file_rewriter.py"
            p.write_text(
                "import os, signal, sys, time\n"
                "stop = False\n"
                "def _stop(*_): global stop; stop = True\n"
                "signal.signal(signal.SIGTERM, _stop)\n"
                "signal.signal(signal.SIGINT, _stop)\n"
                "files = sys.argv[1:]\n"
                "pid = os.getpid()\n"
                "deadline = time.monotonic() + 45.0\n"
                "rev = 1\n"
                "try:\n"
                "    while not stop and time.monotonic() < deadline and os.getppid() != 1:\n"
                "        t0 = time.monotonic()\n"
                "        for idx, path in enumerate(files):\n"
                "            if stop:\n"
                "                break\n"
                "            tmp = f'{path}.tmp.{pid}'\n"
                "            body = ''.join(f'busy_file_{idx:02d} line {ln:02d} rev={rev}\\n' for ln in range(1, 41))\n"
                "            with open(tmp, 'w', encoding='utf-8') as fh:\n"
                "                fh.write(body)\n"
                "            os.replace(tmp, path)\n"
                "        rev += 1\n"
                "        rem = 0.1 - (time.monotonic() - t0)\n"
                "        if rem > 0 and not stop:\n"
                "            time.sleep(rem)\n"
                "finally:\n"
                "    for path in files:\n"
                "        tmp = f'{path}.tmp.{pid}'\n"
                "        try:\n"
                "            os.unlink(tmp)\n"
                "        except OSError:\n"
                "            pass\n",
                encoding="utf-8",
            )
            self._file_rewriter = p
        return self._file_rewriter


# ---------------------------------------------------------------------------
# Shared measurement helpers
# ---------------------------------------------------------------------------


def _spawn(
    ctx: RunContext,
    binary: Path,
    run_dir: Path,
    *,
    args: list[str] | None = None,
    cwd: Path | None = None,
    watch_text: str | None = None,
) -> EmbedEditor:
    return EmbedEditor(
        binary,
        run_dir,
        config_mode=ctx.config_mode,
        user_config_src=ctx.user_config_src,
        args=args,
        cwd=cwd,
        cmd_prefix=ctx.cmd_prefix,
        extra_env=ctx.extra_env,
        watch_text=watch_text,
    )


def _adaptive_lua(
    ed: EmbedEditor,
    body_lua: str,
    *,
    setup_iter_lua: str = "",
    reset_iter_lua: str = "",
    arg: Any = None,
    timeout: float = 90.0,
) -> dict[str, Any]:
    """Run 1 untimed warmup probe, then time `body_lua` (repeating to >= 20 ms if probe < 5 ms)."""
    code = f"""
    local arg = ...
    local function run_n(n)
      local total_ns = 0
      for _ = 1, n do
        {setup_iter_lua}
        local t0 = vim.uv.hrtime()
        {body_lua}
        total_ns = total_ns + (vim.uv.hrtime() - t0)
        {reset_iter_lua}
      end
      return total_ns / 1e6
    end
    local probe_ms = run_n(1)
    local reps = 1
    local total_ms
    if probe_ms < {MIN_SAMPLE_MS} then
      local per = math.max(probe_ms, 0.005)
      reps = math.min(math.max(2, math.ceil(({TARGET_BATCH_MS} * 1.25) / per)), 4096)
      total_ms = run_n(reps)
      while total_ms < {TARGET_BATCH_MS} and reps < 4096 do
        per = math.max(total_ms / reps, 0.005)
        local est = math.max(reps * 2, math.ceil(({TARGET_BATCH_MS} * 1.25) / per))
        reps = math.min(est, 4096)
        total_ms = run_n(reps)
      end
    else
      total_ms = run_n(1)
    end
    return {{ value = total_ms / reps, reps = reps, total_ms = total_ms }}
    """
    return ed.lua(code, arg, timeout=timeout)


def _screenpos(ed: EmbedEditor, line: int, col: int = 1) -> tuple[int, int]:
    pos = ed.lua("return vim.fn.screenpos(vim.api.nvim_get_current_win(), ..., 1)", line)
    if pos["row"] <= 0:
        raise RuntimeError(f"line {line} is not visible on screen: {pos}")
    row = pos["row"] - 1
    col0 = pos["col"] - 1 + (col - 1)
    return row, col0


def _measure_normal_keys(ed: EmbedEditor, *, pairs_count: int = 20, spacing_s: float = 0.005) -> list[float]:
    ed.lua("vim.api.nvim_win_set_cursor(0, {10, 0}); vim.cmd('normal! zt'); vim.cmd('redraw')")
    row10, _ = _screenpos(ed, 10, 1)
    row11, _ = _screenpos(ed, 11, 1)
    samples: list[float] = []
    for _ in range(pairs_count):
        samples.append(ed.key_latency("j", lambda r=row11: ed.cursor[0] == r))
        if spacing_s > 0:
            time.sleep(spacing_s)
        samples.append(ed.key_latency("k", lambda r=row10: ed.cursor[0] == r))
        if spacing_s > 0:
            time.sleep(spacing_s)
    return samples


def _measure_insert_keys(ed: EmbedEditor, *, spacing_s: float = 0.005) -> list[float]:
    ed.lua(
        "vim.api.nvim_buf_set_lines(0, 10, 10, false, {''}); "
        "vim.api.nvim_win_set_cursor(0, {11, 0}); vim.cmd('normal! zt'); vim.cmd('redraw')"
    )
    row, col = _screenpos(ed, 11, 1)
    # Untimed mode switch + first char so mode-enter latency does not skew Insert typing.
    ed.key_latency("il", lambda r=row, c=col: ed.cell(r, c) == "l")
    if spacing_s > 0:
        time.sleep(spacing_s)
    samples: list[float] = []
    for idx, ch in enumerate(TYPED_40, start=1):
        target_col = col + idx
        if ch == " ":
            ms = ed.key_latency(" ", lambda r=row, c=target_col + 1: ed.cursor == (r, c))
        else:
            ms = ed.key_latency(ch, lambda r=row, c=target_col, w=ch: ed.cell(r, c) == w)
        samples.append(ms)
        if spacing_s > 0:
            time.sleep(spacing_s)
    ed.notify("nvim_input", ["<Esc>"])
    ed.settle(min_s=0.05, quiet_ms=50.0, timeout=5.0)
    return samples


def _measure_scroll_keys(ed: EmbedEditor) -> list[float]:
    ed.lua("vim.api.nvim_win_set_cursor(0, {10000, 0}); vim.cmd('normal! zz'); vim.cmd('redraw')")
    ed.settle(min_s=0.05, quiet_ms=50.0)
    top_lnum = int(ed.lua("return vim.fn.line('w0')"))
    top_row, _ = _screenpos(ed, top_lnum, 1)
    samples: list[float] = []
    keys = ["<C-d>", "<C-u>"] * 15 + ["j"] * 10
    for k in keys:
        with ed.cond:
            prev_top = ed.row_text(top_row)
            prev_cur = ed.cursor
        if k in ("<C-d>", "<C-u>"):
            ms = ed.key_latency(k, lambda r=top_row, t=prev_top: ed.row_text(r) != t)
        else:
            ms = ed.key_latency(
                k,
                lambda r=top_row, t=prev_top, cur=prev_cur: ed.cursor[0] != cur[0] or ed.row_text(r) != t,
            )
        samples.append(ms)
        time.sleep(0.005)
    return samples


def _start_busy_load(
    ed: EmbedEditor, fx: Fixtures, run_dir: Path
) -> list[subprocess.Popen]:
    """Open 20 trial-local files as hidden buffers, start an endless :terminal split, and spawn 2x 10 Hz writers."""
    files = fx.make_busy_files(run_dir)
    ed.lua(
        """
        local files, py, gen = ...
        vim.o.hidden = true
        vim.o.autoread = true
        local main_win = vim.api.nvim_get_current_win()
        local main_buf = vim.api.nvim_get_current_buf()
        for _, path in ipairs(files) do
          local b = vim.fn.bufadd(path)
          vim.fn.bufload(b)
        end
        vim.cmd('botright 8split')
        local tbuf = vim.api.nvim_create_buf(true, false)
        vim.api.nvim_win_set_buf(0, tbuf)
        vim.bo[tbuf].scrollback = 200
        _G.__bench_endless_started = false
        _G.__bench_endless_exited = false
        vim.fn.termopen({ py, gen }, {
          on_stdout = function() _G.__bench_endless_started = true end,
          on_exit = function() _G.__bench_endless_exited = true end,
        })
        vim.api.nvim_set_current_win(main_win)
        vim.api.nvim_win_set_buf(main_win, main_buf)
        vim.cmd('redraw')
        """,
        [str(p) for p in files],
        sys.executable,
        str(fx.gen_endless()),
        timeout=25.0,
    )
    deadline = time.monotonic() + 10.0
    while time.monotonic() < deadline:
        if ed.lua("return _G.__bench_endless_started", timeout=5.0):
            break
        if ed.lua("return _G.__bench_endless_exited", timeout=5.0):
            raise RuntimeError("endless :terminal exited before producing output")
        time.sleep(0.01)
    else:
        raise TimeoutError("endless :terminal did not produce output within 10s")

    rewriter = fx.file_rewriter()
    p1 = subprocess.Popen(
        [sys.executable, str(rewriter), *[str(p) for p in files[:10]]],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    p2 = subprocess.Popen(
        [sys.executable, str(rewriter), *[str(p) for p in files[10:]]],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    time.sleep(0.15)
    if p1.poll() is not None or p2.poll() is not None:
        terminate_proc(p1, grace_s=1.0)
        terminate_proc(p2, grace_s=1.0)
        raise RuntimeError("file_rewriter exited before key measurement")
    return [p1, p2]


def _assert_busy_load_alive(ed: EmbedEditor, writers: list[subprocess.Popen]) -> None:
    if any(w.poll() is not None for w in writers):
        raise RuntimeError("file_rewriter exited before busy key measurement finished")
    if ed.lua("return _G.__bench_endless_exited", timeout=5.0):
        raise RuntimeError("endless :terminal exited before busy key measurement finished")


# ---------------------------------------------------------------------------
# Row runners (19 rows)
# ---------------------------------------------------------------------------


def row_start_empty(ctx: RunContext, binary: Path, run_dir: Path) -> dict[str, Any]:
    ed = _spawn(ctx, binary, run_dir, args=[])
    try:
        ms = ed.wait_first_screen(None, timeout=30.0)
        return {"value": ms, "reps": 1}
    finally:
        ed.close()


def row_start_2k(ctx: RunContext, binary: Path, run_dir: Path) -> dict[str, Any]:
    ed = _spawn(ctx, binary, run_dir, args=[str(ctx.fixtures.file_2k())], watch_text="bench_line_000001")
    try:
        ms = ed.wait_first_screen("bench_line_000001", timeout=30.0)
        return {"value": ms, "reps": 1}
    finally:
        ed.close()


def row_start_20k(ctx: RunContext, binary: Path, run_dir: Path) -> dict[str, Any]:
    ed = _spawn(ctx, binary, run_dir, args=[str(ctx.fixtures.file_20k())], watch_text="bench_line_000001")
    try:
        ms = ed.wait_first_screen("bench_line_000001", timeout=30.0)
        return {"value": ms, "reps": 1}
    finally:
        ed.close()


def row_start_worktrees(ctx: RunContext, binary: Path, run_dir: Path) -> dict[str, Any]:
    repo = ctx.fixtures.worktrees_repo()
    ed = _spawn(ctx, binary, run_dir, args=[str(repo / "main.lua")], cwd=repo, watch_text="bench_wt_main")
    try:
        ms = ed.wait_first_screen("bench_wt_main", timeout=30.0)
        return {"value": ms, "reps": 1}
    finally:
        ed.close()


def row_key_normal(ctx: RunContext, binary: Path, run_dir: Path) -> dict[str, Any]:
    ed = _spawn(ctx, binary, run_dir, args=[str(ctx.fixtures.file_2k())])
    try:
        ed.wait_first_screen("bench_line_000001", timeout=30.0)
        ed.settle()
        samples = _measure_normal_keys(ed, pairs_count=20, spacing_s=0.005)
        return {"value": percentile(samples, 50.0), "samples": samples, "reps": len(samples)}
    finally:
        ed.close()


def row_key_insert(ctx: RunContext, binary: Path, run_dir: Path) -> dict[str, Any]:
    ed = _spawn(ctx, binary, run_dir, args=[str(ctx.fixtures.file_2k())])
    try:
        ed.wait_first_screen("bench_line_000001", timeout=30.0)
        ed.settle()
        samples = _measure_insert_keys(ed, spacing_s=0.005)
        return {"value": percentile(samples, 50.0), "samples": samples, "reps": len(samples)}
    finally:
        ed.close()


def row_scroll(ctx: RunContext, binary: Path, run_dir: Path) -> dict[str, Any]:
    ed = _spawn(ctx, binary, run_dir, args=[str(ctx.fixtures.file_20k_txt())])
    try:
        ed.wait_first_screen("plain_line_000001", timeout=30.0)
        ed.settle()
        samples = _measure_scroll_keys(ed)
        return {"value": percentile(samples, 50.0), "samples": samples, "reps": len(samples)}
    finally:
        ed.close()


def row_scroll_ts(ctx: RunContext, binary: Path, run_dir: Path) -> dict[str, Any]:
    ed = _spawn(ctx, binary, run_dir, args=[str(ctx.fixtures.file_20k())])
    try:
        ed.wait_first_screen("bench_line_000001", timeout=30.0)
        ed.lua(
            "local b = vim.api.nvim_get_current_buf(); "
            "if not vim.treesitter.highlighter.active[b] then pcall(vim.treesitter.start, b, 'lua') end; "
            "assert(vim.treesitter.highlighter.active[b], 'treesitter lua highlighter not active')"
        )
        ed.settle(min_s=0.25, quiet_ms=200.0)
        samples = _measure_scroll_keys(ed)
        return {"value": percentile(samples, 50.0), "samples": samples, "reps": len(samples)}
    finally:
        ed.close()


def _row_open_mb(mb: int) -> Callable[[RunContext, Path, Path], dict[str, Any]]:
    def _run(ctx: RunContext, binary: Path, run_dir: Path) -> dict[str, Any]:
        target = ctx.fixtures.log_mb(mb)
        ed = _spawn(ctx, binary, run_dir, args=[])
        try:
            ed.wait_first_screen(None, timeout=30.0)
            ed.settle()
            ed.lua(
                "local esc = vim.fn.fnameescape(...); "
                "_G.__bench_open_cmd = 'silent edit! ' .. esc; "
                "_G.__bench_wipe_cmd = 'silent bwipeout! ' .. esc",
                str(target),
                timeout=10.0,
            )
            return _adaptive_lua(
                ed,
                "vim.cmd(_G.__bench_open_cmd); "
                "assert(vim.api.nvim_buf_line_count(0) > 1000, 'file not loaded'); "
                "vim.cmd('redraw')",
                reset_iter_lua=(
                    "vim.cmd('silent enew!'); "
                    "pcall(vim.cmd, _G.__bench_wipe_cmd)"
                ),
                timeout=90.0,
            )
        finally:
            ed.close()

    return _run


def row_undo_redo_1k(ctx: RunContext, binary: Path, run_dir: Path) -> dict[str, Any]:
    ed = _spawn(ctx, binary, run_dir, args=[str(ctx.fixtures.file_2k())])
    try:
        ed.wait_first_screen("bench_line_000001", timeout=30.0)
        ed.settle()
        ed.lua(
            """
            vim.o.undolevels = 2000
            for i = 1, 1000 do
              vim.api.nvim_buf_set_lines(0, 0, 1, false, {'local undo_step_' .. i .. ' = ' .. i})
              vim.o.undolevels = vim.o.undolevels
            end
            vim.cmd('redraw')
            """,
            timeout=30.0,
        )
        return _adaptive_lua(
            ed,
            "for _ = 1, 1000 do vim.cmd('silent undo') end; "
            "for _ = 1, 1000 do vim.cmd('silent redo') end; "
            "vim.cmd('redraw')",
            timeout=90.0,
        )
    finally:
        ed.close()


def row_term_10mb(ctx: RunContext, binary: Path, run_dir: Path) -> dict[str, Any]:
    done_file = run_dir / "term_10mb.done"
    ed = _spawn(ctx, binary, run_dir, args=[])
    try:
        ed.wait_first_screen(None, timeout=30.0)
        ed.settle()
        ed.lua(
            """
            local py, gen, done_path = ...
            vim.cmd('enew!') -- the start screen of a configuration may be a modified buffer
            local buf = vim.api.nvim_get_current_buf()
            vim.bo[buf].scrollback = 200
            _G.__bench_term = { t_start = vim.uv.hrtime(), t_first = nil, t_exit = nil, done = false }
            vim.fn.termopen({ py, gen }, {
              on_stdout = function()
                if not _G.__bench_term.t_first then
                  _G.__bench_term.t_first = vim.uv.hrtime()
                end
              end,
              on_exit = function()
                vim.cmd('redraw')
                _G.__bench_term.t_exit = vim.uv.hrtime()
                _G.__bench_term.done = true
                local fh = io.open(done_path, 'w')
                if fh then
                  fh:write('1')
                  fh:close()
                end
              end,
            })
            """,
            sys.executable,
            str(ctx.fixtures.gen_10mib()),
            str(done_file),
            timeout=20.0,
        )
        deadline = time.monotonic() + 60.0
        while time.monotonic() < deadline:
            if done_file.is_file():
                break
            if ed.eof:
                raise EOFError("editor exited before term_10mb finished")
            time.sleep(0.01)
        else:
            raise TimeoutError("term_10mb did not finish within 60s")
        ms = ed.lua(
            "local t = _G.__bench_term; assert(t.done and t.t_exit, 'term_10mb not done'); "
            "return ((t.t_exit - (t.t_first or t.t_start)) / 1e6)",
            timeout=10.0,
        )
        return {"value": float(ms), "reps": 1}
    finally:
        ed.close()


def row_lsp_complete_3k(ctx: RunContext, binary: Path, run_dir: Path) -> dict[str, Any]:
    ed = _spawn(ctx, binary, run_dir, args=[str(ctx.fixtures.file_2k())])
    try:
        ed.wait_first_screen("bench_line_000001", timeout=30.0)
        ed.settle()
        ed.lua(
            """
            local py, lsp, root = ...
            local buf = vim.api.nvim_get_current_buf()
            vim.o.completeopt = 'menu,menuone,noselect,fuzzy'
            local cid = vim.lsp.start({
              name = 'bench_fake',
              cmd = { py, lsp },
              root_dir = root,
              cmd_env = { FL_ITEMS = '3000', FL_DELAY = '0' },
            })
            assert(cid and cid > 0, 'failed to start fake lsp')
            local ok = vim.wait(15000, function()
              local c = vim.lsp.get_client_by_id(cid)
              return c ~= nil and c.initialized
            end, 10)
            assert(ok, 'fake lsp did not initialize')
            vim.lsp.completion.enable(true, cid, buf, { autotrigger = false })
            vim.api.nvim_buf_set_lines(buf, 0, 0, false, { 'get' })
            vim.api.nvim_win_set_cursor(0, { 1, 3 })
            vim.api.nvim_create_autocmd('CompleteChanged', {
              buffer = buf,
              callback = function()
                _G.__bench_comp_done = vim.uv.hrtime()
              end,
            })
            vim.cmd('startinsert!')
            vim.cmd('redraw')
            """,
            sys.executable,
            str(FAKE_LSP),
            str(ctx.fixtures.root),
            timeout=25.0,
        )
        # Insert mode ends inside of nvim_feedkeys(..., 'x'), so each round is a call of its own and <C-e> is typed.
        deadline = time.monotonic() + 5.0
        while ed.lua("return vim.fn.mode()", timeout=5.0) != "i":  # :startinsert is done after the call that made it
            if time.monotonic() > deadline:
                raise TimeoutError("Insert mode does not begin")
            time.sleep(0.005)
        samples: list[float] = []
        for _ in range(1 + LSP_ROUNDS):
            samples.append(
                float(
                    ed.lua(
                        """
                        assert(vim.fn.mode() == 'i', 'not in Insert mode')
                        _G.__bench_comp_done = nil
                        local t0 = vim.uv.hrtime()
                        vim.lsp.completion.get()
                        local ok = vim.wait(15000, function() return _G.__bench_comp_done ~= nil end, 1)
                        assert(ok, 'lsp completion timed out')
                        vim.cmd('redraw')
                        local ms = (vim.uv.hrtime() - t0) / 1e6
                        assert(#vim.fn.complete_info({ 'items' }).items > 0, 'lsp completion returned 0 items')
                        return ms
                        """,
                        timeout=25.0,
                    )
                )
            )
            ed.notify("nvim_input", ["<C-e>"])
            deadline = time.monotonic() + 5.0
            while ed.lua("return vim.fn.pumvisible()", timeout=5.0) != 0:
                if time.monotonic() > deadline:
                    raise TimeoutError("the completion menu stays open after <C-e>")
                time.sleep(0.005)
        return {"value": percentile(samples[1:], 50.0), "reps": LSP_ROUNDS}
    finally:
        ed.close()


def row_search_300k(ctx: RunContext, binary: Path, run_dir: Path) -> dict[str, Any]:
    ed = _spawn(ctx, binary, run_dir, args=[str(ctx.fixtures.file_300k())])
    try:
        ed.wait_first_screen("row_000001", timeout=30.0)
        ed.settle()
        return _adaptive_lua(
            ed,
            "local hits = 0; "
            "while vim.fn.search('NEEDLE_MATCH_TOKEN', 'W') > 0 do hits = hits + 1 end; "
            "assert(hits == 10, 'expected 10 search hits, got ' .. hits); "
            "vim.cmd('redraw')",
            setup_iter_lua="vim.api.nvim_win_set_cursor(0, {1, 0}); vim.cmd('nohlsearch')",
            timeout=90.0,
        )
    finally:
        ed.close()


def row_sub_300k(ctx: RunContext, binary: Path, run_dir: Path) -> dict[str, Any]:
    ed = _spawn(ctx, binary, run_dir, args=[str(ctx.fixtures.file_300k())])
    try:
        ed.wait_first_screen("row_000001", timeout=30.0)
        ed.settle()
        return _adaptive_lua(
            ed,
            "vim.cmd('silent %s/sub_target_old/sub_target_new/g'); "
            "assert(vim.fn.getline(10):find('sub_target_new', 1, true), 'sub did not apply'); "
            "vim.cmd('redraw')",
            reset_iter_lua="vim.cmd('silent undo')",
            timeout=90.0,
        )
    finally:
        ed.close()


def row_quickfix_20k(ctx: RunContext, binary: Path, run_dir: Path) -> dict[str, Any]:
    qf_dir = ctx.fixtures.qf_dir()
    ed = _spawn(ctx, binary, run_dir, args=[], cwd=qf_dir)
    try:
        ed.wait_first_screen(None, timeout=30.0)
        ed.settle()
        ed.lua(
            """
            local q = {}
            for i = 1, 20000 do
              q[i] = {
                filename = string.format('file_%02d.rs', (i - 1) % 20),
                lnum = ((i - 1) % 60) + 1,
                col = 1,
                text = 'diagnostic entry ' .. i,
              }
            end
            _G.__bench_qf = q
            """,
            timeout=20.0,
        )
        return _adaptive_lua(
            ed,
            "vim.fn.setqflist(_G.__bench_qf, 'r'); vim.cmd('silent copen'); vim.cmd('redraw')",
            reset_iter_lua="vim.cmd('silent cclose'); vim.fn.setqflist({}, 'f')",
            timeout=90.0,
        )
    finally:
        ed.close()


def row_mem_100_cycles(ctx: RunContext, binary: Path, run_dir: Path) -> dict[str, Any]:
    target = ctx.fixtures.file_2k()
    ed = _spawn(ctx, binary, run_dir, args=[])
    try:
        ed.wait_first_screen(None, timeout=30.0)
        ed.settle()
        ed.lua(
            """
            local path = vim.fn.fnameescape(...)
            for _ = 1, 100 do
              vim.cmd('silent edit! ' .. path)
              vim.cmd('silent enew!')
              vim.cmd('silent bwipeout! ' .. path)
            end
            collectgarbage('collect')
            collectgarbage('collect')
            vim.cmd('redraw')
            """,
            str(target),
            timeout=60.0,
        )
        ed.settle(min_s=0.20, quiet_ms=150.0)
        ed.lua(
            "vim.wait(150, function() return false end, 50); "
            "collectgarbage('collect'); collectgarbage('collect')",
            timeout=10.0,
        )
        ed.settle(min_s=0.05, quiet_ms=50.0)
        fp = process_footprint_mib(ed.proc.pid)
        if fp is None:
            fp = float(ed.lua("return vim.uv.resident_set_memory()", timeout=10.0)) / MIB
        return {"value": fp, "reps": 100}
    finally:
        ed.close()


def row_yank_put(ctx: RunContext, binary: Path, run_dir: Path) -> dict[str, Any]:
    ed = _spawn(ctx, binary, run_dir, args=[str(ctx.fixtures.file_2k())])
    try:
        ed.wait_first_screen("bench_line_000001", timeout=30.0)
        ed.settle()
        # The terminal screen of rvim takes copies itself, as this screen then does; other editors do not know the option
        # and go on with the program of their provider, as they do in a terminal.
        try:
            ed.request("nvim_ui_set_option", ["rvim_clipboard", True], timeout=5.0)
        except RuntimeError:
            pass
        return _adaptive_lua(
            ed,
            "vim.cmd('normal! 500yy'); vim.cmd('normal! p'); vim.cmd('redraw')",
            setup_iter_lua="vim.api.nvim_win_set_cursor(0, {1, 0})",
            reset_iter_lua="vim.cmd('silent undo')",
            timeout=60.0,
        )
    finally:
        ed.close()


def row_busy_key_normal(ctx: RunContext, binary: Path, run_dir: Path) -> dict[str, Any]:
    ed = _spawn(ctx, binary, run_dir, args=[str(ctx.fixtures.file_2k())])
    writers: list[subprocess.Popen] = []
    try:
        ed.wait_first_screen("bench_line_000001", timeout=30.0)
        ed.settle()
        writers = _start_busy_load(ed, ctx.fixtures, run_dir)
        samples = _measure_normal_keys(ed, pairs_count=20, spacing_s=0.020)
        _assert_busy_load_alive(ed, writers)
        return {"value": percentile(samples, 50.0), "samples": samples, "reps": len(samples)}
    finally:
        for w in writers:
            terminate_proc(w, grace_s=1.0)
        ed.close()


def row_busy_key_insert(ctx: RunContext, binary: Path, run_dir: Path) -> dict[str, Any]:
    ed = _spawn(ctx, binary, run_dir, args=[str(ctx.fixtures.file_2k())])
    writers: list[subprocess.Popen] = []
    try:
        ed.wait_first_screen("bench_line_000001", timeout=30.0)
        ed.settle()
        writers = _start_busy_load(ed, ctx.fixtures, run_dir)
        samples = _measure_insert_keys(ed, spacing_s=0.020)
        _assert_busy_load_alive(ed, writers)
        return {"value": percentile(samples, 50.0), "samples": samples, "reps": len(samples)}
    finally:
        for w in writers:
            terminate_proc(w, grace_s=1.0)
        ed.close()


ROWS: list[RowSpec] = [
    RowSpec("start_empty", "ms", False, None, 6.0, 18.0, "Start empty until first painted screen", row_start_empty),
    RowSpec("start_2k", "ms", False, None, 8.0, 22.0, "Start 2,000-line file until first screen with text", row_start_2k),
    RowSpec("start_20k", "ms", False, None, 10.0, 26.0, "Start 20,000-line file until first screen with text", row_start_20k),
    RowSpec("start_worktrees", "ms", False, None, 10.0, 28.0, "Start in a git repo with 10 worktrees", row_start_worktrees),
    RowSpec("key_normal", "ms", True, None, 16.0, 28.0, "Normal-mode key-to-frame latency (j/k)", row_key_normal),
    RowSpec("key_insert", "ms", True, None, 16.0, 28.0, "Insert-mode key-to-frame latency (typing)", row_key_insert),
    RowSpec("scroll", "ms", True, None, 18.0, 30.0, "Scroll 20k plain text (<C-d>/<C-u>/j)", row_scroll),
    RowSpec("scroll_ts", "ms", True, None, 22.0, 38.0, "Scroll 20k Lua with tree-sitter", row_scroll_ts),
    RowSpec("open_1mb", "ms", False, None, 12.0, 24.0, "Open 1 MB log file + redraw", _row_open_mb(1)),
    RowSpec("open_10mb", "ms", False, None, 18.0, 30.0, "Open 10 MB log file + redraw", _row_open_mb(10)),
    RowSpec("open_50mb", "ms", False, None, 32.0, 48.0, "Open 50 MB log file + redraw", _row_open_mb(50)),
    RowSpec("undo_redo_1k", "ms", False, None, 16.0, 28.0, "Undo and redo of 1,000 changes", row_undo_redo_1k),
    RowSpec("term_10mb", "ms", False, None, 26.0, 38.0, ":terminal output of 10 MiB", row_term_10mb),
    RowSpec("lsp_complete_3k", "ms", False, None, 22.0, 36.0, "LSP completion of 3,000 items (fake server)", row_lsp_complete_3k),
    RowSpec("search_300k", "ms", False, None, 24.0, 38.0, "Search across 300,000 lines", row_search_300k),
    RowSpec("sub_300k", "ms", False, None, 28.0, 42.0, ":%s across 300,000 lines", row_sub_300k),
    RowSpec("quickfix_20k", "ms", False, None, 20.0, 32.0, "Quickfix 20,000 entries + :copen", row_quickfix_20k),
    RowSpec("mem_100_cycles", "MiB", False, None, 28.0, 52.0, "Footprint after 100 open/close cycles", row_mem_100_cycles),
    RowSpec("yank_put", "ms", False, None, 14.0, 26.0, "Yank 500 lines and put", row_yank_put),
    RowSpec(
        "busy_key_normal",
        "ms",
        True,
        BUSY_KEY_P99_LIMIT_MS,
        36.0,
        52.0,
        "Normal key while 2 writers rewrite 20 files at 10 Hz + endless :terminal",
        row_busy_key_normal,
    ),
    RowSpec(
        "busy_key_insert",
        "ms",
        True,
        BUSY_KEY_P99_LIMIT_MS,
        36.0,
        52.0,
        "Insert key while 2 writers rewrite 20 files at 10 Hz + endless :terminal",
        row_busy_key_insert,
    ),
]

ROWS_BY_NAME: dict[str, RowSpec] = {r.name: r for r in ROWS}
