#!/usr/bin/env python3
"""TUI: every cell of `grid_line` events reaches the terminal, also after the screen grew.

The editor runs in a `:terminal` of nvim 0.12.6, which reads back the character and the attributes
of each cell. Generated text (ASCII, wide, combining and control characters, repeated cells, tabs)
is shown with several options, and the terminal is made wider, narrower and wider than ever. Each
screen must equal the one nvim 0.12.6 draws in the same place.

The TUI has room for a row of the widest screen so far; the row buffer is reused for each event.

Usage: tui_grid_cells_parity.py [rvi-binary]
"""
from __future__ import annotations

import json
import random
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
PIECES = ["alpha", "beta 42", "漢字", "한글", "é", "e\u0301", "😀", "\t", "\x01", "  ", "=" * 30, "-" * 7, "~", "x"]
STEPS = [
    "",
    "set number list listchars=tab:>-,trail:~",
    "exe 'normal! 25Gzt'",
    "set nowrap cursorline | exe 'normal! 12l'",
    "COLUMNS 170",
    "set rightleft",
    "set norightleft wrap | vsplit | exe 'normal! G'",
    "COLUMNS 47",
    "only | exe 'normal! gg'",
    "COLUMNS 230",
    "set nonumber nolist colorcolumn=20,200 | redraw!",
    "silent %s/a/漢/ge | nohlsearch | exe 'normal! gg'",
    "silent %d",
]
HOST = r"""
local spec = vim.json.decode(io.open('spec.json'):read('a'))
vim.o.lines, vim.o.columns, vim.o.laststatus, vim.o.cmdheight = 34, 240, 0, 1
vim.cmd('vsplit | enew')
local child = vim.api.nvim_get_current_win()
vim.api.nvim_win_set_width(child, spec.columns)
local job = vim.fn.jobstart(spec.cmd, { term = true, env = spec.env, clear_env = true })
local function screen()
  vim.cmd('redraw')
  local rows, width = {}, vim.api.nvim_win_get_width(child)
  for row = 0, vim.api.nvim_win_get_height(child) - 1 do
    local cells = {}
    for col = 0, width - 1 do
      local cell = vim.api.nvim__inspect_cell(1, row, col)
      local attrs = cell[2] or {}
      local names = vim.tbl_keys(attrs)
      table.sort(names)
      for i, name in ipairs(names) do names[i] = name .. '=' .. tostring(attrs[name]) end
      cells[#cells + 1] = cell[1] .. '<' .. table.concat(names, ',') .. '>'
    end
    rows[#rows + 1] = table.concat(cells, '|')
  end
  return rows
end
-- Wait until the status line shows `mark` and then nothing was drawn for `spec.quiet` ms.
local buf = vim.api.nvim_win_get_buf(child)
local function settled(mark)
  local tick, since
  return vim.wait(20000, function()
    local now = vim.api.nvim_buf_get_changedtick(buf)
    if now ~= tick then tick, since = now, vim.uv.now() end
    return vim.uv.now() - since > spec.quiet
      and table.concat(vim.api.nvim_buf_get_lines(buf, 0, -1, false), '\n'):find(mark, 1, true) ~= nil
  end, 20)
end
local function mark(i, columns) return ('STEP%02d.%d.'):format(i, columns) end
local out, width = {}, spec.columns
assert(settled('READY'), 'the editor did not start')
for i, step in ipairs(spec.steps) do
  local columns = step:match('^COLUMNS (%d+)$')
  if columns then
    width = tonumber(columns)
    vim.api.nvim_win_set_width(child, width)
    settled(mark(i - 1, width))
    step = ''
  end
  if type(spec.marker) == 'string' then
    vim.fn.chansend(job, (':%s %d\r'):format(spec.marker, i))
  else
    local status = ('let &statusline = "STEP" . "%02d.%%{&columns}."'):format(i)
    vim.fn.chansend(job, ':' .. (step == '' and '' or step .. ' | ') .. status .. ' | echo ""\r')
  end
  local done = settled(mark(i, width))
  out[i] = { done = done, rows = screen() }
end
vim.fn.jobstop(job)
io.open('out.json', 'w'):write(vim.json.encode(out))
vim.cmd('qall!')
"""


def lines(seed: int) -> list[str]:
    rng = random.Random(seed)
    made = ["".join(rng.choice(PIECES) for _ in range(rng.randrange(0, 40))) for _ in range(70)]
    return ["READY", "x" * 400, "漢" * 150, " " * 90, *made]


def drive(binary: str, files: dict[str, str], setup: str, steps: list[str], columns: int = 100, quiet: int = 500,
          marker: str | None = None) -> list[dict]:
    """The screen of the editor on `text` after each step, as nvim's terminal shows it.

    The Ex command `marker`, when given, does step N itself and puts the mark in the status line."""
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        for name, text in files.items():
            (home / name).write_text(text, encoding="utf-8")
        (home / "host.lua").write_text(HOST, encoding="utf-8")
        # Without `bce`: how a terminal shows an erased part of a coloured line is not our matter.
        env = editor_env(binary, home, TERM="tmux-256color", COLORTERM="truecolor", LANG="en_US.UTF-8")
        spec = {
            "cmd": [binary, "--clean", "-n", "-i", "NONE", "-c", setup, "text"],
            "env": env,
            "steps": steps,
            "columns": columns,
            "quiet": quiet,
            "marker": marker,
        }
        (home / "spec.json").write_text(json.dumps(spec), encoding="utf-8")
        oracle = oracle_path()
        command = [oracle, "--clean", "-n", "-i", "NONE", "--headless", "-c", "luafile host.lua", "-c", "cquit"]
        done = subprocess.run(command, cwd=home, env=editor_env(oracle, home, LANG="en_US.UTF-8"),
                              capture_output=True, text=True, timeout=280)
        assert (home / "out.json").exists(), done.stderr[-800:]
        return json.loads((home / "out.json").read_text(encoding="utf-8"))


def screens(binary: str, seed: int) -> list[dict]:
    setup = "set laststatus=2 noruler noshowcmd noswapfile shortmess+=F | hi A ctermfg=1 cterm=bold | hi B ctermbg=2 | call matchadd('A', 'alpha') | call matchadd('B', '[=-]\\+')"
    return drive(binary, {"text": "\n".join(lines(seed)) + "\n"}, setup, STEPS)


def main() -> None:
    binary = str(Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve())
    cells = 0
    for seed in (1, 2):
        want, got = screens(str(oracle_path()), seed), screens(binary, seed)
        for step, a, b in zip(STEPS, want, got, strict=True):
            assert a["done"], f"seed {seed}, {step!r}: nvim 0.12.6 never settled"
            assert b["done"], f"seed {seed}, {step!r}: the editor never settled"
            for row, (x, y) in enumerate(zip(a["rows"], b["rows"], strict=True)):
                assert x == y, f"seed {seed}, {step!r}, row {row}:\n  nvim {x[:1500]}\n  got  {y[:1500]}"
                cells += x.count("|") + 1
    print(f"tui_grid_cells_parity: ok ({cells} cells match nvim 0.12.6)")


if __name__ == "__main__":
    main()
