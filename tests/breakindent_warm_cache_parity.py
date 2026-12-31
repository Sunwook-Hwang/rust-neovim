#!/usr/bin/env python3
"""A warm breakindent entry survives a cpoptions change until the buffer is edited."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

RUNTIME = Path(__file__).resolve().parents[1] / "runtime"
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

PROBE = r"""
local api = vim.api
vim.o.columns, vim.o.lines = 60, 24
vim.wo.wrap, vim.wo.linebreak, vim.wo.breakindent = true, false, true
vim.wo.breakindentopt = 'min:5,list:-1'
vim.o.showbreak = '>'
vim.bo.tabstop = 4
vim.bo.formatlistpat = [[^[\t]CD\s\+]]
local function indent(suffix)
  if suffix then
    api.nvim_set_current_line('\tCD ' .. ('wide 한글 é '):rep(15) .. suffix)
  end
  api.nvim_win_set_cursor(0, { 1, 0 })
  vim.cmd('redraw!')
  local win = vim.fn.getwininfo(api.nvim_get_current_win())[1]
  local spaces = 0
  while spaces < win.width and vim.fn.screenstring(win.winrow + 1, win.wincol + spaces) == ' ' do
    spaces = spaces + 1
  end
  return spaces
end
local cpo = vim.o.cpoptions:gsub('l', '')
vim.o.cpoptions = cpo
local warm = indent('')
vim.o.cpoptions = cpo .. 'l'
local cached = indent()
-- Replacing the line with identical bytes still advances changedtick.
local changed = indent('')
vim.o.cpoptions = cpo
io.stdout:write(vim.json.encode({ warm, cached, changed, indent('마침') }))
"""

EXPECTED = [7, 7, 4, 7]


def check(binary: Path, runtime: Path | None) -> None:
    env = os.environ.copy()
    env.pop("VIMRUNTIME", None)
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    with tempfile.TemporaryDirectory(prefix="breakindent-warm-") as tmp:
        env["XDG_STATE_HOME"] = str(Path(tmp, "state"))
        probe = Path(tmp, "probe.lua")
        probe.write_text(PROBE, encoding="utf-8")
        result = subprocess.run(
            [binary, "--headless", "--clean", "-i", "NONE", "-n", "-l", probe],
            env=env, cwd=tmp, stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=20,
        )
    if result.returncode:
        raise SystemExit(f"{binary} exited {result.returncode}: {result.stderr}")
    got = json.loads(result.stdout)
    if got != EXPECTED:
        raise SystemExit(f"{binary}: expected {EXPECTED}, got {got}")
    print(f"[OK] {binary}: breakindent keeps the cached indent until the buffer is edited")


if __name__ == "__main__":
    if ORACLE.is_file():
        check(ORACLE, None)
    check(Path(sys.argv[1]).resolve(), RUNTIME)
