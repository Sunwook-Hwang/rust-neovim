# make-test: skip (run by tests/run_parity_verifiers.py)
"""Shared harness for tests/parity: run one Lua probe on rvim and on official Neovim.

Each run gets its own HOME and XDG_CONFIG_HOME/XDG_DATA_HOME/XDG_STATE_HOME/XDG_CACHE_HOME, empty
and with the same path for both editors, `-i NONE`, and an explicit env. The probe writes its result
to `$PARITY_RESULT`.
"""

from __future__ import annotations

import atexit
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any, Callable, Mapping, Sequence

TESTS = Path(__file__).resolve().parents[1]
ROOT = TESTS.parent
if str(TESTS) not in sys.path:
    sys.path.insert(0, str(TESTS))

from _editor_env import runtime_for, same_directory  # noqa: E402
from _mode_harness import lua_env  # noqa: E402

OFFICIAL_NVIM = Path(os.environ.get("OFFICIAL_NVIM", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))


def binaries(name: str) -> tuple[Path, Path]:
    """Return (rvim, official nvim); exit 0 with SKIP when official nvim is missing."""
    if len(sys.argv) < 2:
        raise SystemExit(f"usage: {name} <rvim-binary>")
    rvim = Path(sys.argv[1]).resolve()
    if not rvim.is_file():
        raise SystemExit(f"{name}: rvim binary not found: {rvim}")
    if not OFFICIAL_NVIM.is_file():
        print(f"{name}: SKIP official nvim not found at {OFFICIAL_NVIM} (set OFFICIAL_NVIM)")
        raise SystemExit(0)
    return with_runtime(rvim), OFFICIAL_NVIM


def with_runtime(binary: Path) -> Path:
    """A build-tree binary (no bundled `share/nvim/runtime`) gets the repo runtime via a wrapper;
    `isolated_env` drops VIMRUNTIME, so the wrapper sets it after that."""
    runtime = runtime_for(binary)
    if runtime != TESTS.parent / "runtime":
        return binary
    wrap_dir = Path(tempfile.mkdtemp(prefix="parity-bin-"))
    atexit.register(shutil.rmtree, wrap_dir, True)
    wrapper = wrap_dir / "nvim"
    wrapper.write_text(f'#!/bin/sh\nVIMRUNTIME="{runtime}" exec "{binary}" "$@"\n', encoding="utf-8")
    wrapper.chmod(0o755)
    return wrapper


def isolated_env(home: Path, extra: Mapping[str, str] | None = None) -> dict[str, str]:
    env = lua_env()
    env.pop("VIMRUNTIME", None)
    env.pop("VIM", None)
    env.pop("NVIM", None)
    env.pop("NVIM_LISTEN_ADDRESS", None)
    for key in ("CONFIG", "DATA", "STATE", "CACHE"):
        d = home / key.lower()
        d.mkdir(parents=True, exist_ok=True)
        env[f"XDG_{key}_HOME"] = str(d)
    env["HOME"] = str(home)
    if extra:
        env.update(extra)
    return env


def run_probe(
    binary: Path,
    probe: str,
    *,
    cwd: Path | None = None,
    env: Mapping[str, str] | None = None,
    args: Sequence[str] = (),
    pre_args: Sequence[str] = (),
    timeout: float = 120,
    parse: Callable[[str], Any] = json.loads,
    home: Path | None = None,
) -> Any:
    """Run `probe` (Lua source) with `-l` on `binary`; return the parsed `$PARITY_RESULT`.

    `home` keeps the XDG dirs across runs (multi-phase tests); default is a fresh one.
    """
    with same_directory() as tdp:
        script = tdp / "probe.lua"
        script.write_text(probe, encoding="utf-8")
        result = tdp / "result.out"
        run_env = isolated_env(home or tdp / "home", env)
        run_env["PARITY_RESULT"] = str(result)
        cmd = [str(binary), "--headless", "-u", "NONE", "-i", "NONE", "-n",
               *pre_args, "-l", str(script), *args]
        proc = subprocess.run(cmd, cwd=str(cwd or tdp), env=run_env,
                              capture_output=True, text=True, timeout=timeout,
                              stdin=subprocess.DEVNULL)
        if not result.is_file():
            raise AssertionError(
                f"{binary}: no result (rc={proc.returncode})\n"
                f"stdout:\n{proc.stdout[-2000:]}\nstderr:\n{proc.stderr[-2000:]}")
        return parse(result.read_text(encoding="utf-8"))


def diff_lines(a: Any, b: Any, path: str = "") -> list[str]:
    """Short structural diff of two JSON-like values."""
    if isinstance(a, dict) and isinstance(b, dict):
        out: list[str] = []
        for k in sorted(set(a) | set(b), key=str):
            p = f"{path}.{k}" if path else str(k)
            if k not in a:
                out.append(f"{p}: missing in rvim; nvim={json.dumps(b[k])[:300]}")
            elif k not in b:
                out.append(f"{p}: missing in nvim; rvim={json.dumps(a[k])[:300]}")
            else:
                out.extend(diff_lines(a[k], b[k], p))
        return out
    if isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        out = []
        for i, (x, y) in enumerate(zip(a, b)):
            out.extend(diff_lines(x, y, f"{path}[{i}]"))
        return out
    if a != b:
        return [f"{path or '<root>'}: rvim={json.dumps(a)[:300]} nvim={json.dumps(b)[:300]}"]
    return []


def report(name: str, rvim_value: Any, nvim_value: Any, *, extra_failures: Sequence[str] = ()) -> int:
    """Print PASS/FAIL for rvim vs nvim; return the process exit code."""
    failures = [*diff_lines(rvim_value, nvim_value), *extra_failures]
    if failures:
        print(f"{name}: FAIL rvim != official nvim ({len(failures)} diffs)", file=sys.stderr)
        for line in failures[:40]:
            print(f"  {line}", file=sys.stderr)
        return 1
    print(f"{name}: PASS rvim == official nvim")
    return 0


def compare(name: str, probe: str, *, check: Callable[[Any], list[str]] | None = None,
            normalize: Callable[[Any], Any] | None = None, **kw: Any) -> int:
    """Run `probe` on both binaries and compare their results.

    `check(rvim_result)` returns extra failures for fixed expectations (guards a vacuous match).
    `normalize(result)` runs on both results first (e.g. parse JSON text whose key order is random).
    """
    rvim, nvim = binaries(name)
    got = run_probe(rvim, probe, **kw)
    ref = run_probe(nvim, probe, **kw)
    if normalize:
        got, ref = normalize(got), normalize(ref)
    return report(name, got, ref, extra_failures=check(got) if check else ())
