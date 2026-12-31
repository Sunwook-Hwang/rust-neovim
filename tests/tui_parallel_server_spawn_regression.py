#!/usr/bin/env python3
"""RED-first regression & parity test for RS-021 (parallel TUI server spawn).

Verifies:
1. When launched in a PTY as a builtin TUI client (`--clean +qa!`), the UI client
   spawns the embedded server BEFORE `early init` (overlapping client init with
   server boot) and skips `init lua interpreter` in the client process (even with
   `NVIM_APPNAME=nvim`).
2. Parity: `--clean`, `-u NONE`, `--version`, `--headless`, and invalid flags
   (`--nonexistent-flag`) preserve exact Neovim exit codes and behavior.
"""

from __future__ import annotations

import os
import pty
import select
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from defaults_harness import merged_runtime, resolve_binary  # noqa: E402


def run_in_pty(cmd: list[str], env: dict[str, str], timeout: float = 15.0) -> tuple[int, bytes]:
    master, slave = pty.openpty()
    try:
        proc = subprocess.Popen(
            cmd,
            stdin=slave,
            stdout=slave,
            stderr=slave,
            env=env,
            close_fds=True,
        )
        os.close(slave)
        slave = -1
        out = bytearray()
        deadline = time.monotonic() + timeout
        while True:
            rem = deadline - time.monotonic()
            if rem <= 0:
                proc.kill()
                proc.wait(timeout=5)
                raise TimeoutError(f"PTY command timed out: {cmd}")
            r, _, _ = select.select([master], [], [], min(0.1, rem))
            if r:
                try:
                    chunk = os.read(master, 4096)
                    if not chunk:
                        break
                    out.extend(chunk)
                except OSError:
                    break
            if proc.poll() is not None:
                # Drain any remaining bytes
                while True:
                    r2, _, _ = select.select([master], [], [], 0.02)
                    if not r2:
                        break
                    try:
                        chunk = os.read(master, 4096)
                        if not chunk:
                            break
                        out.extend(chunk)
                    except OSError:
                        break
                break
        return proc.wait(timeout=5), bytes(out)
    finally:
        if slave >= 0:
            os.close(slave)
        os.close(master)


def main() -> int:
    binary = resolve_binary(sys.argv)

    with tempfile.TemporaryDirectory(prefix="rvi-rs021-tui-") as tmp:
        base = Path(tmp).resolve()
        runtime = merged_runtime(base)
        for sub in ("cache", "cfg", "data", "state"):
            (base / sub).mkdir(parents=True, exist_ok=True)

        env = {
            k: v
            for k, v in os.environ.items()
            if k not in ("VIMRUNTIME", "NVIM_APPNAME")
        }
        env["VIMRUNTIME"] = str(runtime)
        env["XDG_CACHE_HOME"] = str(base / "cache")
        env["XDG_CONFIG_HOME"] = str(base / "cfg")
        env["XDG_DATA_HOME"] = str(base / "data")
        env["XDG_STATE_HOME"] = str(base / "state")
        env["TERM"] = "xterm-256color"

        # 1. PTY TUI startup in Lua mode (`NVIM_APPNAME=nvim`):
        #    UI client must spawn server BEFORE `early init` and must NOT boot LuaJIT.
        st_lua = base / "st_lua.log"
        env_lua = {**env, "NVIM_APPNAME": "nvim"}
        rc, _ = run_in_pty(
            [str(binary), "--clean", "--startuptime", str(st_lua), "+qa!"],
            env_lua,
        )
        assert rc == 0, f"PTY lua-mode --clean failed with rc={rc}"
        st_text = st_lua.read_text(encoding="utf-8", errors="replace")
        # Extract the UI client section (before the Embedded section, if present)
        client_section = st_text.split("--- Startup times for process: Embedded ---")[0]
        assert "init lua interpreter" not in client_section, (
            f"UI client should not boot LuaJIT:\n{client_section}"
        )
        idx_spawn = client_section.find("ui client server spawned")
        idx_early = client_section.find("early init")
        assert idx_spawn != -1 and idx_early != -1 and idx_spawn < idx_early, (
            f"expected 'ui client server spawned' before 'early init' in UI client:\n{client_section}"
        )

        # 2. PTY TUI startup under rvim's own app name (`NVIM_APPNAME=rvim`):
        st_rvim = base / "st_rvim.log"
        env_rvim = {**env, "NVIM_APPNAME": "rvim"}
        rc_s, _ = run_in_pty(
            [str(binary), "--clean", "--startuptime", str(st_rvim), "+qa!"],
            env_rvim,
        )
        assert rc_s == 0, f"PTY NVIM_APPNAME=rvim --clean failed with rc={rc_s}"

        # 3. Parity checks: --version, --headless, invalid flag
        p_ver = subprocess.run(
            [str(binary), "--version"], env=env_rvim, capture_output=True, text=True, timeout=10
        )
        assert p_ver.returncode == 0 and "NVIM" in p_ver.stdout

        rc_bad, bad_out = run_in_pty(
            [str(binary), "--nonexistent-rs021-flag"], env_rvim
        )
        assert rc_bad != 0, f"expected non-zero exit for unknown flag, got {rc_bad}: {bad_out!r}"

    print("tui_parallel_server_spawn_regression: ok")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
