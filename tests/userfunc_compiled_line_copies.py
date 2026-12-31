#!/usr/bin/env python3
"""RS-044: user-function bodies are parsed once per definition, not copied per call.

`gg=G` on 600 Lua lines calls runtime `GetLuaIndent()` (try/finally wrapper around
`GetLuaIndentIntern()`) about 600 times. Before RS-044 every call copied each executed
body line for `do_cmdline` (~10k copies, `RVI_USERFUNC_STATS_PATH` -> `line_copies`).
Compiled bodies copy none. The indent result must be byte-identical to official nvim.
"""

from __future__ import annotations

# mode: bare --clean (Lua defaults)

import json
import subprocess
import sys
import tempfile
from pathlib import Path
from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
MAX_COPIES = 200

PROBE = r"""
enew!
setlocal filetype=lua
runtime indent/lua.vim
let s:src = ['local function f(a, b)', 'if a > b then', 'local t = {', 'x = a + b,', '}', 'return t.x', 'else', 'return b', 'end', 'end']
call setline(1, repeat(s:src, 60))
silent normal! gg=G
call writefile(getline(1, '$'), $PROBE_OUT)
qa!
"""


def run(binary: str, td: Path, tag: str, env_extra: dict[str, str]) -> list[str]:
    probe = td / "probe.vim"
    probe.write_text(PROBE, encoding="utf-8")
    out = td / f"out_{tag}.txt"
    env = editor_env(binary, PROBE_OUT=str(out), **env_extra)
    if "VIMRUNTIME" not in env_extra:
        env.pop("VIMRUNTIME", None)
    p = subprocess.run(
        [binary, "--clean", "--headless", "-i", "NONE", "-S", str(probe)],
        env=env, capture_output=True, text=True, timeout=60,
    )
    if not out.exists():
        raise SystemExit(f"FAIL {tag}: no output rc={p.returncode}\n{p.stderr}")
    return out.read_text(encoding="utf-8").splitlines()


def main() -> int:
    rvi = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "build/reovim/bin/nvim")
    ref = oracle_path()
    if not ref:
        print("FAIL: official nvim not found in PATH", file=sys.stderr)
        return 1
    with tempfile.TemporaryDirectory(prefix="userfunc-copies-") as td_str:
        td = Path(td_str)
        stats = td / "stats.json"
        got = run(rvi, td, "rvi", {
            "VIMRUNTIME": str(ROOT / "runtime"),
            "RVI_USERFUNC_STATS_PATH": str(stats),
        })
        want = run(ref, td, "nvim", {})
        if got != want:
            bad = next(i for i, (a, b) in enumerate(zip(got + [None], want + [None])) if a != b)
            print(f"FAIL userfunc_compiled_line_copies: indent differs at line {bad + 1}: "
                  f"rvi={got[bad:bad + 1]!r} nvim={want[bad:bad + 1]!r}", file=sys.stderr)
            return 1
        if not stats.exists():
            print("FAIL userfunc_compiled_line_copies: RVI_USERFUNC_STATS_PATH not written", file=sys.stderr)
            return 1
        copies = json.loads(stats.read_text(encoding="utf-8"))["line_copies"]
    if copies > MAX_COPIES:
        print(f"FAIL userfunc_compiled_line_copies: line_copies={copies} > {MAX_COPIES} "
              "(function bodies re-copied per call)", file=sys.stderr)
        return 1
    print(f"PASS userfunc_compiled_line_copies (line_copies={copies}, {len(want)} lines == nvim)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
