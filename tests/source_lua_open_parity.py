#!/usr/bin/env python3
"""Lua :source uses a successful file open to decide whether to fire SourcePost."""

import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile

RUNTIME = Path(__file__).resolve().parents[1] / "runtime"
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

PROBE = r"""
local files = { 'regular', 'socket', 'directory', 'unreadable', 'dangling', 'fifo' }
local events = {}
vim.api.nvim_create_autocmd({ 'SourcePre', 'SourcePost' }, {
  pattern = '*.lua',
  callback = function(ev)
    events[#events + 1] = ev.event
  end,
})
local result = {}
for _, name in ipairs(files) do
  events = {}
  vim.g.fixture_sourced = false
  local ok, err = pcall(vim.cmd, 'source ' .. name .. '.lua')
  local message = err and tostring(err):match('E%d+:[^\n]*') or ''
  result[name] = { ok, message, events, vim.g.fixture_sourced }
end
io.stdout:write(vim.json.encode(result))
"""

FIFO_WRITER = r"""
import sys

with open(sys.argv[1], 'wb') as pipe:
    # Write more than a pipe buffer. The writer cannot close before LuaJIT
    # starts reading, even though :source opened its own stream first.
    pipe.write(b'-- padding\n' * 262144)
    pipe.write(b'vim.g.fixture_sourced = true\n')
"""


def run(binary: Path, runtime: Path | None) -> dict:
    env = os.environ.copy()
    env.pop("VIMRUNTIME", None)
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    # Keep the local socket path below the Unix pathname limit.
    with tempfile.TemporaryDirectory(prefix="source-lua-", dir="/tmp") as tmp:
        root = Path(tmp).resolve()
        env["XDG_STATE_HOME"] = str(root / "state")
        (root / "probe.lua").write_text(PROBE, encoding="utf-8")
        (root / "regular.lua").write_text("vim.g.fixture_sourced = true\n")
        (root / "directory.lua").mkdir()
        (root / "dangling.lua").symlink_to("missing.lua")
        unreadable = root / "unreadable.lua"
        unreadable.write_text("vim.g.fixture_sourced = true\n")
        unreadable.chmod(0)
        os.mkfifo(root / "fifo.lua")
        with socket.socket(socket.AF_UNIX) as fixture:
            fixture.bind(str(root / "socket.lua"))
            writer = subprocess.Popen(
                [sys.executable, "-c", FIFO_WRITER, root / "fifo.lua"],
                stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
            )
            try:
                result = subprocess.run(
                    [binary, "--headless", "--clean", "-i", "NONE", "-n", "-l", "probe.lua"],
                    cwd=root, env=env, stdin=subprocess.DEVNULL,
                    capture_output=True, text=True, timeout=20, check=True,
                )
                got = json.loads(result.stdout.replace(str(root), "<fixture>"))
                expect_readable = os.access(unreadable, os.R_OK)
                for name, expected in {
                    "regular": [True, "", ["SourcePre", "SourcePost"], True],
                    "socket": [False, "E484", ["SourcePre"], False],
                    "directory": [False, "E484", [], False],
                    "unreadable": [True, "", ["SourcePre", "SourcePost"], True]
                    if expect_readable else [False, "E484", ["SourcePre"], False],
                    "dangling": [False, "E484", ["SourcePre"], False],
                    "fifo": [True, "", ["SourcePre", "SourcePost"], True],
                }.items():
                    ok, message, events, sourced = got[name]
                    actual = [ok, message.partition(":")[0], events, sourced]
                    if actual != expected:
                        raise SystemExit(f"{binary}: {name}: expected {expected}, got {got[name]}")
                assert writer.wait(timeout=5) == 0, "FIFO writer failed"
            finally:
                if writer.poll() is None:
                    writer.kill()
                    writer.wait()
    return got


if __name__ == "__main__":
    reference = run(ORACLE, None) if ORACLE.is_file() else None
    binary = Path(sys.argv[1]).resolve()
    candidate = run(binary, RUNTIME)
    if reference is not None and reference != candidate:
        raise SystemExit(f"{binary}: expected {reference}, got {candidate}")
    print("source_lua_open_parity: Lua source errors and events match")
