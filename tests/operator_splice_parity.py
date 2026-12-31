#!/usr/bin/env python3
"""Compare extmarks and complete byte/line notifications for ASCII operators."""

import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
PROBE = r"""
local a = vim.api
local output = {}
local text = 'Abc dEf GhI'
local ns = a.nvim_create_namespace('operator-splice-parity')
for _, keys in ipairs({'gUU', 'guu', 'g??', 'V~', 'Vr-', '5r-'}) do
  vim.cmd.enew({bang = true})
  local buf = a.nvim_get_current_buf()
  a.nvim_buf_set_lines(buf, 0, -1, false, {'other', text, 'last'})
  a.nvim_win_set_cursor(0, {2, 0})
  local ids = {}
  for col = 0, #text do
    for _, gravity in ipairs({false, true}) do
      ids[#ids + 1] = a.nvim_buf_set_extmark(buf, ns, 1, col, {right_gravity = gravity})
    end
  end
  local bytes, lines, order, intermediate = {}, {}, {}, {}
  local tick = a.nvim_buf_get_changedtick(buf)
  assert(a.nvim_buf_attach(buf, false, {
    on_bytes = function(_, _, event_tick, ...)
      bytes[#bytes + 1] = {event_tick - tick, ...}
      order[#order + 1] = 'bytes'
      intermediate[#intermediate + 1] = a.nvim_buf_get_lines(buf, 1, 2, true)[1]
    end,
    on_lines = function(_, _, event_tick, ...)
      lines[#lines + 1] = {event_tick - tick, ...}
      order[#order + 1] = 'lines'
    end,
  }))
  vim.cmd('normal! ' .. keys)
  local marks = {}
  for _, id in ipairs(ids) do
    marks[#marks + 1] = a.nvim_buf_get_extmark_by_id(buf, ns, id, {})
  end
  output[keys] = {
    text = a.nvim_get_current_line(), bytes = bytes, lines = lines, marks = marks,
    order = order, intermediate = intermediate,
  }
end
io.write(vim.json.encode(output) .. '\n')
"""


def run(binary: Path, script: Path, runtime: Path | None) -> dict:
    env = editor_env(str(binary.resolve()))
    if runtime:
        env["VIMRUNTIME"] = str(runtime)
    result = subprocess.run(
        [str(binary.resolve()), "--headless", "--clean", "-i", "NONE", "-n", "-l", str(script)],
        env=env, capture_output=True, text=True, timeout=30,
    )
    assert result.returncode == 0, f"{binary}: {result.stdout}\n{result.stderr}"
    return json.loads(result.stdout)


def main() -> None:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim")
    with TemporaryDirectory(prefix="operator-splice-") as tmp:
        script = Path(tmp) / "probe.lua"
        script.write_text(PROBE, encoding="utf-8")
        assert ORACLE.is_file(), f"Neovim 0.12.6 oracle not found at {ORACLE}"
        version = subprocess.check_output([str(ORACLE), "--version"], text=True).splitlines()[0]
        assert version == "NVIM v0.12.6", f"unexpected oracle {version} at {ORACLE}"
        got = run(binary, script, ROOT / "runtime")
        want = run(ORACLE, script, None)
        diff = [(keys, field, got[keys][field], expected) for keys, values in want.items()
                for field, expected in values.items() if got[keys][field] != expected]
        assert not diff, "operator splice parity mismatches:\n" + "\n".join(map(str, diff))
    print("operator_splice_parity: case, ROT13, Visual ~ and r notifications match Neovim 0.12.6")


if __name__ == "__main__":
    main()
