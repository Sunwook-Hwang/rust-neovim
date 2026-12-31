#!/usr/bin/env python3
"""What a command that makes, stores or drops a value costs next to nvim 0.12.6.

Releasing a List, Dictionary or String set up the walk over nested values, stack included, also when
there was nothing below the value, and a "text" without a backslash was copied twice. Compares the
retired instructions of a `:for` loop around each command, less those of the empty loop. The limits
above 1 hold what is reached; the rest of the difference is not in the values but in reading the command.
usage: value_command_cost_parity.py [binary]; the limits are for the release build, which users run: the verify build (thin LTO)
takes 5 to 13 % more.
"""

import os
import sys
import tempfile
from pathlib import Path

import _work_meter
from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
COUNT = 60000
SETUP = "let l = [1] | let d = {'a': 1} | let s = 'abc'"
# The command, and how much of nvim's work it may take: 2 to 3 % over what the release build takes.
ROWS = [
    ("let x=1", 0.95),
    ("let x=[]", 1.0),
    ("let x={}", 1.05),
    ("let x={'a':1}", 1.09),
    ("let x=[1]", 0.97),
    ("let x=[1,2,3]", 0.88),
    ("let x=[[]]", 0.99),
    ("let x=l", 0.98),
    ("let x=d", 0.98),
    ("let x='a'", 1.05),
    ('let x="a"', 1.03),
    ('let x="aaaa"', 0.965),
    ("call len([])", 0.96),
    ("call setqflist([])", 1.03),
    # A walk over a list with values, which script code may change: it allocates nothing.
    ("let [z]=l", 1.01),
    # 0.781 until the typed views of a value (a58d1d45), 0.811 since.
    ("for z in l | endfor", 0.83),
    ("call map(l, '1')", 0.97),
    ("call filter(l, '1')", 0.97),
    ("call setqflist([{'text': 'a'}], 'r')", 1.04),
]


def work(binary: Path, home: str, body: str) -> int:
    step = f"vim.api.nvim_exec2([==[{SETUP}\nfor i in range({COUNT})\n{body}\nendfor]==], {{}}) return true"
    env = editor_env(binary, home)
    return _work_meter.usual_work(lambda: _work_meter.lua_work(binary, env, "", step)[0], 5)


def main() -> int:
    default = ROOT / "build/reovim/bin/nvim"
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else default).resolve()
    if not _work_meter.available():
        print("SKIP: no per-process instruction count here")
        return 0
    failed = 0
    with tempfile.TemporaryDirectory(prefix="value-command-") as home:
        empty = {b: work(b, home, "") for b in (ORACLE, binary)}
        for body, limit in ROWS:
            want, used = ((work(b, home, body) - empty[b]) / COUNT for b in (ORACLE, binary))
            over = used > limit * want
            failed += over
            print(f"{body}: {used:.0f}, nvim {want:.0f}, {used / want:.3f}x" + (f" (limit {limit}x)" if over else ""))
    print(f"FAIL ({failed})" if failed else f"PASS ({len(ROWS)} rows)")
    return int(failed > 0)


if __name__ == "__main__":
    raise SystemExit(main())
