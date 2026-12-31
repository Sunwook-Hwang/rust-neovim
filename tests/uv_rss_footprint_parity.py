#!/usr/bin/env python3
"""`vim.uv.resident_set_memory()` on macOS reports `resident_size`, as libuv 1.52.1 does.

Neovim 0.12.6 pins libuv 1.52.1 (`cmake.deps/deps.txt`), whose `src/unix/darwin.c` returns
`task_info(TASK_BASIC_INFO).resident_size`. libuv 1.53 (Homebrew) switched to `phys_footprint`;
rvim had followed 1.53 (#124). The check: the value agrees with `ps -o rss`, which is the same
counter, and the pinned nvim 0.12.6 (`NVIM_0126` or ~/.local/opt/nvim-0.12.6) passes it too.
"""
from __future__ import annotations

import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _mode_harness import lua_env  # noqa: E402
from defaults_harness import merged_runtime, resolve_binary  # noqa: E402

PROBE = (
    "lua local pid = vim.fn.getpid(); local uv = vim.uv.resident_set_memory();"
    " local fp = vim.fn.system({'footprint', '-p', tostring(pid), '-f', 'bytes'});"
    " local rss = vim.fn.system({'ps', '-o', 'rss=', '-p', tostring(pid)});"
    " io.stdout:write(('UV %d\\nPS %s\\n%s\\n'):format(uv, vim.trim(rss), fp))"
)


def sample(binary: Path, env: dict[str, str]) -> tuple[int, int, int]:
    out = subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "+" + PROBE, "+qa!"],
        capture_output=True, text=True, timeout=60, env=env,
    ).stdout
    uv = int(re.search(r"^UV (\d+)", out, re.M).group(1))
    rss = int(re.search(r"^PS (\d+)", out, re.M).group(1)) * 1024
    fp = int(re.search(r"Footprint: (\d+) B", out).group(1))
    return uv, fp, rss


def check(name: str, binary: Path, env: dict[str, str]) -> None:
    uv, fp, rss = sample(binary, env)
    print(f"{name}: uv {uv} footprint {fp} ps-rss {rss}")
    assert abs(uv - rss) <= max(1024 * 1024, rss // 10), f"{name}: uv {uv} is not resident_size (ps rss {rss})"


def main() -> None:
    if sys.platform != "darwin":
        print("uv rss footprint parity: macOS only, skipped")
        return
    binary = resolve_binary(sys.argv)
    with tempfile.TemporaryDirectory(prefix="uv-rss-") as td:
        base = Path(td)
        env = lua_env({**os.environ, "HOME": str(base), "VIMRUNTIME": str(merged_runtime(base))})
        pinned = os.environ.get("NVIM_0126") or str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")
        oracle = pinned if Path(pinned).is_file() else None
        if oracle:
            check("nvim", Path(oracle), {k: v for k, v in env.items() if k != "VIMRUNTIME"})
        check("rvi", binary, env)
    print("uv rss footprint parity: resident_set_memory reports resident_size like libuv 1.52.1")


if __name__ == "__main__":
    main()
