#!/usr/bin/env python3
"""A ready fast-event Ctrl-C should stop literal :substitute at Neovim's poll point."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env

PROBE = """
local a = vim.api
a.nvim_buf_set_lines(0, 0, -1, false, vim.fn['repeat']({'cat cat cat'}, 5000))
local callbacks, fired = 0, false
local timer = assert(vim.uv.new_timer())
a.nvim_buf_attach(0, false, { on_bytes = function()
  callbacks = callbacks + 1
  if callbacks == 1 then
    timer:start(0, 0, function()
      fired = true
      a.nvim_input(string.char(3))
    end)
  end
end })
local ok = pcall(vim.cmd, '%s/cat/dog/' .. vim.env.SUB_FLAGS)
timer:close()
local changed = 0
for _, line in ipairs(a.nvim_buf_get_lines(0, 0, -1, false)) do
  if line ~= 'cat cat cat' then changed = changed + 1 end
end
vim.fn.writefile({vim.json.encode({ok, fired, callbacks, changed})}, 'observed.json')
vim.cmd('qa!')
"""


def probe(binary: Path, runtime: Path | None, flags: str) -> list:
    with tempfile.TemporaryDirectory(prefix="sub-queued-interrupt-") as tmp:
        root = Path(tmp)
        (root / "probe.lua").write_text(PROBE)
        env = editor_env(binary)
        env.update(SUB_FLAGS=flags, NVIM_LOG_FILE=str(root / "editor.log"))
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        result = subprocess.run(
            [binary, "--headless", "-n", "-u", "NONE", "-i", "NONE", "-S", "probe.lua", "-c", "qa!"],
            cwd=root, env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=15,
        )
        output = root / "observed.json"
        if result.returncode or not output.is_file():
            raise SystemExit(f"{binary}: no substitute result ({result.returncode}): {result.stderr}")
        return json.loads(output.read_text())


CHUNKED_INTERRUPT_PROBE = """
local a = vim.api
local lines = vim.fn['repeat']({'cat cat cat'}, 30000)
a.nvim_buf_set_lines(0, 0, -1, false, lines)
vim.o.undolevels = vim.o.undolevels
local timer = assert(vim.uv.new_timer())
timer:start(1, 0, function()
  a.nvim_input(string.char(3))
end)
local ok = pcall(vim.cmd, '%s/cat/dog/g')
timer:close()
local after = a.nvim_buf_get_lines(0, 0, -1, false)
local changed = 0
for _, line in ipairs(after) do
  if line ~= 'cat cat cat' then changed = changed + 1 end
end
if changed > 0 then
  vim.cmd('undo')
  local undone = a.nvim_buf_get_lines(0, 0, -1, false)
  assert(#undone == #lines, 'undo line count mismatch')
  for i = 1, #lines do
    assert(undone[i] == lines[i], 'undo mismatch at ' .. i)
  end
  vim.cmd('redo')
  local redone = a.nvim_buf_get_lines(0, 0, -1, false)
  assert(#redone == #after, 'redo line count mismatch')
  for i = 1, #after do
    assert(redone[i] == after[i], 'redo mismatch at ' .. i)
  end
end
vim.fn.writefile({vim.json.encode({ok, changed})}, 'chunked_observed.json')
vim.cmd('qa!')
"""


def probe_chunked_interrupt(binary: Path, runtime: Path | None) -> list:
    with tempfile.TemporaryDirectory(prefix="sub-chunked-interrupt-") as tmp:
        root = Path(tmp)
        (root / "probe.lua").write_text(CHUNKED_INTERRUPT_PROBE)
        env = editor_env(binary)
        env["NVIM_LOG_FILE"] = str(root / "editor.log")
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        result = subprocess.run(
            [binary, "--headless", "-n", "-u", "NONE", "-i", "NONE", "-S", "probe.lua", "-c", "qa!"],
            cwd=root, env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=15,
        )
        output = root / "chunked_observed.json"
        if result.returncode or not output.is_file():
            raise SystemExit(
                f"{binary}: chunked interrupt failed ({result.returncode}): {result.stderr}"
            )
        return json.loads(output.read_text())


if __name__ == "__main__":
    binary = Path(sys.argv[1]).resolve()
    runtime = Path(__file__).resolve().parents[1] / "runtime"
    oracle = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
    # The print flag selects the general path with the same replacement and input.
    general = probe(binary, runtime, "gp")
    if oracle.is_file():
        expected = probe(oracle, None, "g")
        assert general == expected, (binary, general, expected)
        assert probe(oracle, None, "gp") == expected, (oracle, expected)
    ok, fired, callbacks, changed = general
    assert not ok and fired and 0 < changed < 5000 and callbacks >= changed, general
    literal = probe(binary, runtime, "g")
    assert literal == general, (binary, literal, general)
    for _ in range(3):
        probe_chunked_interrupt(binary, runtime)
    print(f"substitute_literal_interrupt_parity: stopped after {changed} lines and {callbacks} callbacks")
