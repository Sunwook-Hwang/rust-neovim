#!/usr/bin/env python3
"""What 'inccommand' shows while a command is typed: ranges, modifiers and errors as in nvim.

The preview parses the typed line into a command record of its own and runs the command with it. Each case
types a line in an editor with a screen; the screen during the preview, and the text after it is left with
<Esc> or run with <CR>, must be the same in both editors.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

LINES = [
    "s/a/X", "s/a/X/", "s/a/X/g", "%s/a/X/g", "2,4s/a/X/g", "4,2s/a/X/g", "$,1s/a/X", ".,+1s/a/Xy", "/three/s/e/E/g", "99s/a/X", "0s/a/X", "4,2s/nosuch/X",
    "s/a", "%s/a", "s/a/", "%s/a\\|e/[&]/g", "%s/\\(a\\)\\(.\\)/\\2\\1/", "%s/a/é\\r/g", "%s/\\(/x/", "%s#a#b#g", "%s/a/X/g | s/X/Y/", "silent %s/a/X/g", "keeppatterns 4,1s/a/X/g", "vertical %s/a/X", "%&&", "%sno/a/X/g", "smagic/a/X", "3,1Shout loud", "Shout", "Shout! x y", "nosuch x", "g/a/s/a/X/", "%d",
]  # fmt: skip
DRIVER = r"""
local arg = vim.json.decode(io.open('cases'):read('*a'))
local out = {}
for _, inccommand in ipairs({ 'nosplit', 'split' }) do
  for _, line in ipairs(arg.lines) do
    for _, last in ipairs({ '<Esc>', '<CR>' }) do
      local job = vim.fn.jobstart({ arg.binary, '--clean', '-n', '-i', 'NONE', '--embed' }, { rpc = true })
      vim.rpcrequest(job, 'nvim_ui_attach', 60, 24, { rgb = true })
      local lua = function(code, ...) return vim.rpcrequest(job, 'nvim_exec_lua', code, { ... }) end
      lua([[
        -- Room for messages: a prompt would hold back every request.
        vim.o.inccommand, vim.o.shortmess, vim.o.more, vim.o.cmdheight = ..., vim.o.shortmess .. 'I', false, 6
        vim.api.nvim_buf_set_lines(0, 0, -1, true, { 'one a a', 'two b a', 'three', 'a four a', 'five a' })
        -- A line that ++bad=drop cut: the window of the preview shows its text (#871).
        vim.fn.writefile({ 'cut a a\237\149' }, 'cut', 'b')
        vim.cmd('silent $r ++enc=utf-8 ++bad=drop cut')
        vim.api.nvim_win_set_cursor(0, { 2, 0 })
        vim.api.nvim_create_user_command('Shout', function(o)
          vim.api.nvim_buf_set_lines(0, 0, 0, true, { 'ran ' .. o.line1 .. ' ' .. o.line2 .. o.args })
        end, { nargs = '*', bang = true, range = true, preview = function(o, ns, buf)
          vim.api.nvim_buf_set_lines(0, 0, 1, true, { ('shown %d %d %s %s'):format(o.line1, o.line2, o.args, tostring(o.bang)) })
          if buf then vim.api.nvim_buf_set_lines(buf, 0, -1, true, { 'in the window' }) end
          return buf and 2 or 1
        end })
      ]], inccommand)
      local screen = [[
        vim.cmd('redraw')
        local rows = {}
        for r = 1, vim.o.lines do
          local row = {}
          for c = 1, vim.o.columns do row[c] = vim.fn.screenstring(r, c) end
          rows[r] = table.concat(row)
        end
        return { rows, vim.fn.mode(1), #vim.api.nvim_list_wins(), vim.api.nvim_buf_get_lines(0, 0, -1, true) }
      ]]
      vim.rpcrequest(job, 'nvim_input', ':' .. line:gsub('<', '<lt>'))
      local during = lua(screen)
      vim.rpcrequest(job, 'nvim_input', last)
      out[#out + 1] = { inccommand .. ' :' .. line .. last, during, lua(screen), lua('return { vim.fn.execute("messages"), vim.api.nvim_win_get_cursor(0), vim.fn.undotree().seq_last }') }
      vim.fn.jobstop(job)
    end
  end
end
vim.fn.writefile({ vim.json.encode(out) }, 'out')
vim.cmd('qa!')
"""


def run(binary: str) -> list:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve() / "w"
        home.mkdir()
        (home / "driver.lua").write_text(DRIVER)
        (home / "cases").write_text(json.dumps({"binary": binary, "lines": LINES}))
        # The driver is always nvim; the editor under test is its child.
        done = subprocess.run(
            [str(oracle_path()), "--clean", "-n", "-i", "NONE", "--headless", "-S", "driver.lua", "-c", "cquit 9"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=240,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        return json.loads(out.read_text(errors="replace").replace(str(home), "<home>"))


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    bad = 0
    shown = 0
    for want, got in zip(run(str(oracle_path())), run(rvim), strict=True):
        shown += want[1][0][:5] != ["one a a", "two b a", "three", "a four a", "five a"] and "X" in "".join(want[1][0][:5])
        if want != got:
            bad += 1
            print(f"FAIL {want[0]}\n  rvim {got[1:]}\n  nvim {want[1:]}"[:1500])
    assert shown > 20, f"only {shown} previews changed the screen of nvim"
    print(f"'inccommand' previews: {len(LINES) * 4} typed lines, {shown} shown, {bad} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
