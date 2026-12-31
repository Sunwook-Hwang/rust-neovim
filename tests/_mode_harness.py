"""Shared startup harness for parity and regression tests.

`lua_env()` pins `NVIM_APPNAME=nvim`; `assert_startup_mode()` (or `run_with_mode()`)
checks from an `RVI_LUA_ENTRY_TRACE` file that the process ran the Lua defaults.
"""

from __future__ import annotations

import json
import os
import subprocess
import tempfile
from pathlib import Path
from typing import Literal, Mapping, Sequence

from _editor_env import own_home

StartupMode = Literal["lua"]


def lua_env(
    base_env: Mapping[str, str] | None = None,
    *,
    trace_path: Path | str | None = None,
) -> dict[str, str]:
    """Return an environment forcing Lua startup mode (`NVIM_APPNAME=nvim`).

    Without `base_env` it is this process's own, but with a fresh HOME: the user's configuration and
    the swap directory every other editor uses are not part of a test.
    """
    env = own_home(os.environ) if base_env is None else dict(base_env)
    env["NVIM_APPNAME"] = "nvim"
    if trace_path is not None:
        env["RVI_LUA_ENTRY_TRACE"] = str(trace_path)
    return env


def count_init_defaults(trace_path: Path) -> int:
    """Count `nlua_init_defaults` events recorded in an `RVI_LUA_ENTRY_TRACE` file."""
    if not trace_path.is_file():
        return 0
    count = 0
    for raw in trace_path.read_text(encoding="utf-8", errors="replace").splitlines():
        line = raw.strip()
        if not line:
            continue
        if line.startswith("{"):
            try:
                obj = json.loads(line)
                if obj.get("entry") == "nlua_init_defaults":
                    count += 1
                continue
            except json.JSONDecodeError:
                pass
        if line == "nlua_init_defaults":
            count += 1
    return count


def assert_startup_mode(
    trace_path: Path,
    expected: StartupMode,
    *,
    context: str = "",
) -> None:
    """Assert that a completed process booted in the expected startup mode."""
    hits = count_init_defaults(trace_path)
    prefix = f"{context}: " if context else ""
    if expected == "lua":
        if hits == 0:
            raise AssertionError(
                f"{prefix}expected Lua startup mode (nlua_init_defaults > 0), "
                f"but recorded 0 in {trace_path}"
            )
    else:
        raise ValueError(f"unknown expected startup mode: {expected!r}")


def run_with_mode(
    cmd: Sequence[str],
    mode: StartupMode,
    *,
    env: Mapping[str, str] | None = None,
    cwd: Path | str | None = None,
    timeout: float = 60,
    stdin: int | None = None,
    check: bool = False,
    assert_mode: bool = True,
    allow_untraced_binary: bool = False,
) -> subprocess.CompletedProcess[str]:
    """Run `cmd` with `lua_env` and verify the actual startup mode."""
    with tempfile.NamedTemporaryFile(
        prefix=f"rvi-mode-{mode}-",
        suffix=".jsonl",
        delete=False,
    ) as tf:
        trace_path = Path(tf.name)
    try:
        proc_env = lua_env(env, trace_path=trace_path)
        kwargs: dict[str, object] = {
            "env": proc_env,
            "capture_output": True,
            "text": True,
            "timeout": timeout,
            "check": check,
        }
        if cwd is not None:
            kwargs["cwd"] = cwd
        if stdin is not None:
            kwargs["stdin"] = stdin
        proc = subprocess.run(list(cmd), **kwargs)  # type: ignore[arg-type]
        if assert_mode and proc.returncode == 0:
            if allow_untraced_binary and trace_path.stat().st_size == 0:
                return proc
            assert_startup_mode(trace_path, mode, context=f"cmd={cmd[0]}")
        return proc
    finally:
        trace_path.unlink(missing_ok=True)
