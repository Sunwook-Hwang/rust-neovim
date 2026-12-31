#!/usr/bin/env python3
"""Retention guard: memory comes back after open/edit/undo/wipe cycles of a 60k-line file.

`large_file_cycle_retention.lua` runs `--clean --headless`. It opens a 60k-line Lua file
with treesitter, makes 20 edits that each reparse, undoes, and wipes the buffer, twice. Then
it runs a full Lua GC and reports the physical footprint (the counter libuv 1.53 uses, see
`uv_rss_footprint_parity.py`) at start, at peak, and at the end.

Mac mini baseline (MiB): nvim 0.12.6 ends at 132 after peaking at 372, rvi ends at 77 after
peaking at 192. The guard: rvi keeps no more than nvim (+8 MiB slack), and gives back at
least half of what it grew to at peak. Without a system nvim, only the second check runs.
"""
from __future__ import annotations

import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _mode_harness import lua_env  # noqa: E402
from defaults_harness import merged_runtime, resolve_binary  # noqa: E402

SCRIPT = Path(__file__).resolve().parent / "large_file_cycle_retention.lua"


def cycle(binary: Path, env: dict[str, str], work: Path) -> tuple[int, int, int, int]:
    out = subprocess.run(
        [str(binary), "--clean", "--headless", "-l", str(SCRIPT)],
        capture_output=True, text=True, timeout=300, env={**env, "CYCLE_DIR": str(work)},
    )
    m = re.search(r"CYCLE start (\d+) peak (\d+) end (\d+) looks (\d+)", out.stdout + out.stderr)
    assert m, (out.returncode, out.stdout[-400:], out.stderr[-400:])
    return int(m.group(1)), int(m.group(2)), int(m.group(3)), int(m.group(4))


def main() -> None:
    if sys.platform != "darwin":
        print("large file cycle retention: macOS footprint check only, skipped")
        return
    binary = resolve_binary(sys.argv)
    mib = 1024 * 1024
    with tempfile.TemporaryDirectory(prefix="cycle-ret-") as td:
        base = Path(td)
        env = lua_env({**os.environ, "HOME": str(base), "VIMRUNTIME": str(merged_runtime(base))})
        start, peak, end, looks = cycle(binary, env, base)
        seen = f"rvi: start {start // mib} MiB peak {peak // mib} MiB end {end // mib} MiB, looks {looks}"
        print(seen)
        assert end - start <= (peak - start) // 2, f"rvi keeps more than half of its peak growth ({seen})"
        oracle = os.environ.get("ORACLE_NVIM") or shutil.which("nvim", path="/opt/homebrew/bin:/usr/local/bin")
        if oracle:
            o_env = {k: v for k, v in env.items() if k != "VIMRUNTIME"}
            o_start, o_peak, o_end, _ = cycle(Path(oracle), o_env, base)
            print(f"nvim: start {o_start // mib} MiB peak {o_peak // mib} MiB end {o_end // mib} MiB")
            assert end - start <= o_end - o_start + 8 * mib, "rvi keeps more memory than nvim after the cycles"
    print("large file cycle retention: memory comes back after closing a large buffer")


if __name__ == "__main__":
    main()
