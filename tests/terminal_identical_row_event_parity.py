#!/usr/bin/env python3
"""#115: colour-only terminal damage reports the old row length to on_lines."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
LUA = r"""
local a = vim.api
local b = a.nvim_get_current_buf()
local ch = a.nvim_open_term(b, { on_input = function() end })
vim.cmd.stopinsert()
local events, no_utf = {}, {}
local out = {}
local function send(data)
  a.nvim_chan_send(ch, data)
end
local function current()
  return a.nvim_buf_get_lines(b, 0, 1, false)[1]
end
local function wait_for(test)
  assert(vim.wait(2000, test, 10), vim.inspect(events))
end
local escape = string.char(27)
local function repaint(color, text)
  events, no_utf = {}, {}
  send(escape .. '[1;1H' .. escape .. '[' .. color .. 'm' .. text)
  wait_for(function() return #events > 0 and #no_utf > 0 end)
  assert(current() == text, current())
  out[#out + 1] = { events, no_utf }
end

local row, next_row = 'same 한글 ABC', 'same 한😀 ABC'
send(row)
wait_for(function() return current() == row end)
assert(a.nvim_buf_attach(b, false, {
  utf_sizes = true,
  on_lines = function(_, _, _, ...) events[#events + 1] = {...} end,
}))
assert(a.nvim_buf_attach(b, false, {
  on_lines = function(_, _, _, ...) no_utf[#no_utf + 1] = {...} end,
}))
repaint(31, row)        -- Identical text, including two BMP characters.
repaint(32, next_row)   -- Changed text still reports deletion of the first row.
repaint(33, next_row)   -- A supplementary character adds one UTF-16 code unit.
io.stdout:write(vim.json.encode(out))
"""
EXPECTED = [
    [[[0, 1, 1, 16, 12, 12]], [[0, 1, 1, 16]]],
    [[[0, 1, 1, 16, 12, 12]], [[0, 1, 1, 16]]],
    [[[0, 1, 1, 17, 12, 13]], [[0, 1, 1, 17]]],
]


def run(binary, runtime=None):
    with tempfile.TemporaryDirectory(prefix="terminal-row-event-") as tmp:
        case = Path(tmp) / "case.lua"
        case.write_text(LUA, encoding="utf-8")
        env = editor_env(binary)
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        out = subprocess.run(
            [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-l", str(case)],
            cwd=tmp, env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True,
            timeout=15,
        )
        assert out.returncode == 0, (binary, out.returncode, out.stderr)
        return json.loads(out.stdout)


def main():
    rvim = Path(sys.argv[1]).resolve()
    explicit = os.environ.get("NVIM_0126")
    oracle = Path(explicit or Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")
    if explicit or oracle.is_file():
        version = subprocess.check_output([str(oracle), "--version"], text=True).splitlines()[0]
        assert re.fullmatch(r"NVIM v0\.12\.6", version), (oracle, version)
        want = run(oracle)
        assert want == EXPECTED, (oracle, want)
    got = run(rvim, ROOT / "runtime")
    assert got == EXPECTED, f"got {got}, want {EXPECTED}"
    print("PASS terminal identical-row on_lines byte/UTF-32/UTF-16 parity")


if __name__ == "__main__":
    main()
