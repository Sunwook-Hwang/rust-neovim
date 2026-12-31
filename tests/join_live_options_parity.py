#!/usr/bin/env python3
"""Subsequent :join splices see options changed by a buffer callback."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
RUNTIME = Path(__file__).resolve().parents[1] / "runtime"

PROBE = r"""
local api = vim.api
local function join(lines, update)
  local buf = api.nvim_create_buf(true, false)
  api.nvim_set_current_buf(buf)
  api.nvim_buf_set_lines(buf, 0, -1, true, lines)
  vim.o.joinspaces = false
  vim.bo[buf].formatoptions = 'j'
  local splices = 0
  api.nvim_buf_attach(buf, false, {
    on_bytes = function()
      splices = splices + 1
      if splices == 1 and update then
        update(buf)
      end
    end,
  })
  vim.cmd('1,3join')
  return { api.nvim_get_current_line(), splices }
end

local result = {
  control = join({ 'alpha.', 'beta.', 'gamma' }),
  joinspaces = join({ 'alpha.', 'beta.', 'gamma' }, function()
    vim.o.joinspaces = true
  end),
  formatoptions_M = join({ 'alpha', '한글', 'gamma' }, function(buf)
    vim.bo[buf].formatoptions = 'jM'
  end),
  formatoptions_B = join({ '하나', '둘', '셋' }, function(buf)
    vim.bo[buf].formatoptions = 'jB'
  end),
}
io.stdout:write(vim.json.encode(result))
"""

EXPECTED = {
    "control": ["alpha. beta. gamma", 2],
    "joinspaces": ["alpha. beta.  gamma", 2],
    "formatoptions_M": ["alpha 한글gamma", 2],
    "formatoptions_B": ["하나 둘셋", 2],
}


def check(binary: Path, runtime: Path | None) -> None:
    env = os.environ.copy()
    env.pop("VIMRUNTIME", None)
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    with tempfile.TemporaryDirectory(prefix="join-live-options-") as tmp:
        env["XDG_STATE_HOME"] = str(Path(tmp, "state"))
        probe = Path(tmp, "probe.lua")
        probe.write_text(PROBE, encoding="utf-8")
        run = subprocess.run(
            [binary, "--headless", "--clean", "-i", "NONE", "-n", "-l", probe],
            env=env, cwd=tmp, stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=20,
        )
    if run.returncode:
        raise SystemExit(f"{binary} exited {run.returncode}: {run.stderr}")
    got = json.loads(run.stdout)
    if got != EXPECTED:
        raise SystemExit(f"{binary}: expected {EXPECTED!r}, got {got!r}")
    print(f"[OK] {binary}: :join reads options after on_bytes callbacks")


if __name__ == "__main__":
    if ORACLE.is_file():
        check(ORACLE, None)
    check(Path(sys.argv[1]).resolve(), RUNTIME)
