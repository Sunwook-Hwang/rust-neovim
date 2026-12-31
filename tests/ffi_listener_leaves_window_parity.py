#!/usr/bin/env python3
"""An on_bytes listener writes `ffi.C.curwin` and `ffi.C.curbuf` and leaves them at another window (#811).

The command that made the change is in the middle of its work. nvim 0.12.6 asks for the current buffer
at each step, so it goes on in the other one and damages it. Where that is a rule, this editor does the
same: the texts, 'modified' and the error are compared. Two commands are different on purpose:

- :join measures the lines of the first buffer and then copies those of the second in nvim, into memory
  of the first size. Here it gives up and changes neither buffer.
- undo clears 'modified' of the buffer that was not undone in nvim. Here it is the one that was.

When the listener puts the window back, all commands are equal.
Usage: ffi_listener_leaves_window_parity.py [rvi-binary]
"""
from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
A = ["foo one", "\tfoo two", "foo three", "foo four", "foo five", "foo six", "foo seven", "foo eight"]
B = ["other o1", "\tother o2", "other o3", "other o4"]
COMMANDS = [
    "2,6center 30", "2,6right 30", "2,6left 3", "2,3join", "%s/o/0/g", "%s/\\vo+/0/g", "1,2s/o/0/", "undo", "g/o/s/^/>/",
    "2,4d", "2,4m0", "2,4t0", "2,5normal! Ax", "2,6>", "2,4sort!", "%retab! 3",
]
OWN = {"2,3join": {"a": [A, False], "b": [B, False]}, "undo": {"a": [[""], False], "b": [B, False]}}

SCRIPT = r"""
local ffi = require('ffi')
ffi.cdef[[
  typedef struct window_S win_T;
  typedef struct file_buffer buf_T;
  extern win_T *curwin;
  extern buf_T *curbuf;
  typedef struct { char type[32]; } Error;
  win_T *find_window_by_handle(int window, Error *err);
  buf_T *find_buffer_by_handle(int buffer, Error *err);
]]
local api, C, err = vim.api, ffi.C, ffi.new('Error')
local input = vim.json.decode(io.open(arg[1]):read('*a'))
local answers = {}
for _, back in ipairs({ false, true }) do
  for _, command in ipairs(input.commands) do
    vim.cmd('silent! %bwipeout! | silent! only!')
    vim.cmd('silent! edit A | vsplit | enew')
    local wb = api.nvim_get_current_win()
    vim.cmd('wincmd p')
    local wa = api.nvim_get_current_win()
    local a, b = api.nvim_win_get_buf(wa), api.nvim_win_get_buf(wb)
    api.nvim_buf_set_lines(a, 0, -1, false, input.a)
    api.nvim_buf_set_lines(b, 0, -1, false, input.b)
    vim.bo[a].modified, vim.bo[b].modified = false, false
    local events = 0
    api.nvim_buf_attach(a, false, { on_bytes = function()
      events = events + 1
      if events > 1 then return end
      local w, f = C.curwin, C.curbuf
      C.curwin, C.curbuf = C.find_window_by_handle(wb, err), C.find_buffer_by_handle(b, err)
      if back then C.curwin, C.curbuf = w, f end
    end })
    local ok, message = pcall(vim.cmd, 'silent ' .. command)
    local function state(buffer) return { api.nvim_buf_get_lines(buffer, 0, -1, false), vim.bo[buffer].modified } end
    answers[#answers + 1] = { command = command, back = back, events = events > 0, a = state(a), b = state(b),
      error = not ok and tostring(message):match('E%d+.*') or '' }
  end
end
io.stdout:write(vim.json.encode(answers))
"""


def answers(binary: Path) -> list[dict]:
    with tempfile.TemporaryDirectory() as directory:
        home = Path(directory)
        (home / "input.json").write_text(json.dumps({"commands": COMMANDS, "a": A, "b": B}))
        (home / "script.lua").write_text(SCRIPT)
        run = subprocess.run(
            [str(binary), "--clean", "--headless", "-n", "-i", "NONE", "-l", str(home / "script.lua"), str(home / "input.json")],
            env=editor_env(binary, home), cwd=home, capture_output=True, text=True, timeout=60,
        )
        if run.returncode != 0:
            raise SystemExit(f"{binary}: exit {run.returncode}: {run.stderr[-500:]}")
        return json.loads(run.stdout)


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "rvim").absolute()
    wrong = 0
    for theirs, ours in zip(answers(pinned_nvim()), answers(binary), strict=True):
        own = OWN.get(theirs["command"]) if not theirs["back"] else None
        same = all(ours[k] == own[k] for k in own) if own else ours == theirs
        if not theirs["events"] or not same:
            wrong += 1
            print(f"DIFFERENT {theirs['command']} back={theirs['back']}\n  want {own or theirs}\n  rvim {ours}")
    print(f"ffi_listener_leaves_window_parity: {2 * len(COMMANDS) - wrong}/{2 * len(COMMANDS)} match")
    return wrong != 0


if __name__ == "__main__":
    raise SystemExit(main())
