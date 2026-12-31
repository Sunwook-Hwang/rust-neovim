#!/usr/bin/env python3
# mode: engine-independent core path; bare --clean (default startup mode) as users run it
"""RED-first regression for RS-058 (command-line history tables).

1. Parity: histadd/histdel/histget/histnr/:history across dedupe, move-to-front,
   ring wrap, 'history' resize and a shada round trip match official `nvim`.
2. Shada merge: an entry restored from shada is deduped by a later add
   (the dedupe index must see entries written straight into the table).
3. Cost: 10,000 distinct ':' adds with 'history'=10000 retire at most 5x the instructions of
   2,500 (now 3.7x). Upstream scans the whole ring with strcmp on every add: 14.9x.
"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from defaults_harness import merged_runtime, resolve_binary  # noqa: E402
from _editor_env import editor_env, oracle_path  # noqa: E402
from _work_meter import available, lua_work  # noqa: E402

GROWTH_MAX = 5

PARITY = r"""
set history=50
call histadd(':', 'alpha')
call histadd(':', 'beta')
call histadd(':', 'alpha')
call histadd('/', 'pat')
call histadd('/', 'pat')
call histadd('=', '1+1')
call histadd('@', 'reply')
call histadd('>', 'dbg')
call histdel(':', 'beta')
for i in range(70)
  call histadd(':', 'x' . i)
endfor
call histadd(':', 'x30')
call histadd(':', 'x69')
set history=10
call histadd(':', 'x65')
set history=40
call histadd(':', 'after-grow')
call histadd(':', 'x66')
call histdel(':', -2)
redir => g:out
silent history all
redir END
let g:lines = split(g:out, "\n")
call add(g:lines, 'nr=' . histnr(':') . ' last=' . histget(':', -1) . ' first=' . histget(':', 1))
call add(g:lines, 'search=' . histnr('/') . ' ' . histget('/', -1))
call writefile(g:lines, $OUT)
qa!
"""

SHADA_WRITE = r"""
call histadd(':', 'shared-one')
call histadd(':', 'shared-two')
call histadd('/', 'shared-pat')
qa!
"""

SHADA_READ = r"""
call histadd(':', 'shared-one')
call histadd('/', 'shared-pat')
call histadd(':', 'fresh')
redir => g:out
silent history all
redir END
call writefile(split(g:out, "\n"), $OUT)
qa!
"""

COST_SETUP = "vim.o.history = 10000"
COST = "for i = 1, %d do vim.fn.histadd(':', 'echo ' .. i) end return vim.fn.histnr(':')"


def run(binary: str, script: str, env: dict[str, str], shada: str = "NONE") -> list[str]:
    with tempfile.TemporaryDirectory(prefix="rs058-") as tmp:
        src = Path(tmp) / "probe.vim"
        out = Path(tmp) / "out.txt"
        src.write_text(script)
        run_env = dict(env, OUT=str(out))
        args = [binary, "--clean", "--headless", "-i", shada, "-S", str(src)]
        if shada != "NONE":
            # --clean implies -i NONE; restore shada by name for the round trip.
            args = [binary, "-u", "NONE", "--noplugin", "--headless", "-i", shada, "-S", str(src)]
        subprocess.run(args, env=run_env, timeout=60, check=False,
                       stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return out.read_text().splitlines() if out.exists() else ["<no output>"]


def shada_round_trip(binary: str, env: dict[str, str]) -> list[str]:
    with tempfile.TemporaryDirectory(prefix="rs058-shada-") as tmp:
        shada = str(Path(tmp) / "main.shada")
        run(binary, SHADA_WRITE, env, shada)
        return run(binary, SHADA_READ, env, shada)


def add_work(binary: str, adds: int) -> int:
    """Instructions of `adds` distinct ':' entries added to an empty history."""
    work, last = lua_work(binary, editor_env(binary), COST_SETUP, COST % adds)
    assert last == adds, f"entry {last} after {adds} adds"
    return work


def main() -> int:
    binary = str(resolve_binary(sys.argv))
    runtime_dir = tempfile.TemporaryDirectory(prefix="rs058-rt-")
    env = dict(os.environ, VIMRUNTIME=str(merged_runtime(Path(runtime_dir.name))))
    failures: list[str] = []

    parity = run(binary, PARITY, env)
    merged = shada_round_trip(binary, env)
    if sum("shared-one" in line for line in merged) != 1 or not any("shared-two" in l for l in merged):
        failures.append(f"shada merge dedupe: {merged}")

    reference = oracle_path()
    if reference and Path(reference).resolve() != Path(binary).resolve():
        ref_env = {k: v for k, v in os.environ.items() if k != "VIMRUNTIME"}
        expected = run(reference, PARITY, ref_env)
        if parity != expected:
            failures.append(f"parity :history\n  rvi:  {parity}\n  nvim: {expected}")
        expected_merge = shada_round_trip(reference, ref_env)
        if merged != expected_merge:
            failures.append(f"parity shada\n  rvi:  {merged}\n  nvim: {expected_merge}")
    elif len(parity) < 5:
        failures.append(f"parity probe produced no history: {parity}")

    if available():
        small, large = add_work(binary, 2500), add_work(binary, 10000)
        print(f"distinct adds: 2500 {small / 1e6:.0f}M, 10000 {large / 1e6:.0f}M instructions ({large / small:.1f}x)")
        if large > GROWTH_MAX * small:
            failures.append(f"4x more adds cost {large / small:.1f}x > {GROWTH_MAX}x")
    else:
        print("SKIP: no instruction counter here; the cost of an add is not checked")

    if failures:
        print("FAIL history_lazy_dedupe_regression")
        for f in failures:
            print(" -", f)
        return 1
    print("PASS history_lazy_dedupe_regression")
    return 0


if __name__ == "__main__":
    sys.exit(main())
