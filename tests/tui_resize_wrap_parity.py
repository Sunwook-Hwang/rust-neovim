"""After the terminal changes its size, the screen and the cursor are what a full redraw gives.

The TUI took the cursor to be at the start of the next row once a wrapped line filled a row, while the
terminal still waits at the right edge for the next character. When that character was not printed next,
the moves after it started one row too low: the cursor stood on the row above, at the edge (#593).

The editor runs in a terminal of nvim 0.12.6. After each change of size its screen and cursor are
compared with those after CTRL-L, and with what nvim shows.

Usage: tui_resize_wrap_parity.py [rvi-binary]
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from itertools import zip_longest
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
# Loaded by the editor under test. mark(TEXT) writes OSC 7777;TEXT to its terminal after everything the
# editor has to draw: SafeState comes after the screen is updated, and the timer after that was sent out.
MARKS = r"""
local pending
function _G.mark(text) pending = text end
vim.api.nvim_create_autocmd('SafeState', { callback = function()
  local text = pending
  pending = nil
  if text then vim.defer_fn(function() vim.api.nvim_ui_send('\27]7777;' .. text .. '\27\\') end, 0) end
end })
vim.api.nvim_create_autocmd('VimEnter', { callback = function() mark('started') end })
vim.api.nvim_create_autocmd('VimResized', { callback = function() mark(vim.o.columns .. 'x' .. vim.o.lines) end })
vim.keymap.set('n', '<C-_>', "<Cmd>call v:lua.mark('key')<CR>")
"""
DRIVER = r"""
local out = {}
vim.o.termguicolors, vim.o.lines, vim.o.columns, vim.o.cmdheight, vim.o.laststatus = false, 90, 200, 1, 0
local buf, job, marks
vim.api.nvim_create_autocmd('TermRequest', { callback = function(args)
  local text = args.data.sequence:match('^\27%]7777;(.*)')
  if text then marks[text] = args.data.cursor end
end })
-- Does `change` and waits for the mark `text`: the screen then holds all that the editor drew.
-- Returns the position of the terminal's cursor at the mark.
local function after(text, change)
  marks = {}
  change()
  if not vim.wait(60000, function() return marks[text] end, 5) then
    error('the editor did not write the mark ' .. text)
  end
  -- The lines of the buffer follow the terminal 10 ms later, by a timer that was started before this one.
  local refreshed = false
  vim.defer_fn(function() refreshed = true end, 20)
  vim.wait(60000, function() return refreshed end, 5)
  return marks[text]
end
local function key(keys) return after('key', function() vim.api.nvim_chan_send(job, keys .. '\31') end) end
local function screen(cursor, height)
  local first = math.max(0, vim.api.nvim_buf_line_count(buf) - height)
  local lines = vim.api.nvim_buf_get_lines(buf, first, -1, false)
  for i, line in ipairs(lines) do lines[i] = line:gsub('%s+$', '') end
  return { row = cursor[1] - first - 1, col = cursor[2], lines = lines }
end
local function run(case)
  buf = vim.api.nvim_create_buf(false, true)
  local function size(i) return { width = case.sizes[i][1], height = case.sizes[i][2] } end
  local win = vim.api.nvim_open_win(buf, true, vim.tbl_extend('error', { relative = 'editor', row = 0, col = 0, style = 'minimal' }, size(1)))
  after('started', function()
    job = vim.fn.jobstart({ vim.env.EDITOR_UNDER_TEST, '--clean', '-n', '-i', 'NONE', '--cmd', 'set shortmess+=I noshowcmd noruler laststatus=0',
      '--cmd', 'luafile ' .. vim.env.MARKS, '-c', case.set, '+' .. case.line, vim.env.TEXT },
      { term = true, env = { TERM = 'xterm-256color', NVIM = '', VIMRUNTIME = vim.env.RUNTIME } })
  end)
  -- The answers of the terminal to what the editor asked at its start are before this key.
  key('')
  for i = 2, #case.sizes do
    local name = table.concat(case.sizes[i], 'x')
    local height = case.sizes[i][2]
    local resized = screen(after(name, function() vim.api.nvim_win_set_config(win, size(i)) end), height)
    out[#out + 1] = { name = case.name .. ' to ' .. name, resized = resized, redrawn = screen(key('\12'), height) }
  end
  vim.fn.jobstop(job)
  vim.api.nvim_win_close(win, true)
end
local ok, err = pcall(function()
  for _, case in ipairs(vim.json.decode(vim.env.CASES)) do run(case) end
end)
vim.fn.writefile({ vim.json.encode({ screens = out, error = not ok and err or nil }) }, vim.env.OUT)
vim.cmd('qa!')
"""
WORDS = "the quick brown fox jumps over a lazy dog while seven wizards mix strong liquids".split()
OPTIONS = {
    "wrap": "set wrap",
    "number": "set number",
    "list": "set list showbreak=>",
    "linebreak": "set linebreak breakindent",
    "nowrap": "set nowrap",
}
SIZES = {
    "narrower and taller": [(80, 24), (60, 40)],
    "wider and lower": [(60, 40), (80, 24)],
    "narrower": [(80, 24), (60, 24), (41, 24)],
    "wider": [(41, 24), (60, 24), (80, 24)],
    "taller": [(60, 24), (60, 40)],
    "lower": [(60, 40), (60, 24)],
    "smaller": [(80, 40), (60, 24)],
    "larger": [(60, 24), (80, 40)],
}


def text() -> str:
    """80 lines: prose, wide characters that end at or over the edge, and lines of exactly one row."""
    state, lines = 5, []
    for number in range(80):
        words = []
        state = (state * 1103515245 + 12345) % 2**31
        for _ in range(5 + (state >> 16) % 40):
            state = (state * 1103515245 + 12345) % 2**31
            words.append(WORDS[(state >> 16) % len(WORDS)])
        line = " ".join(words)
        if number % 5 == 3:
            line = "x" * (number % 2) + "가나다라마바사" * (4 + number % 9)
        if number % 7 == 6:
            line = "=" * (60 if number % 2 else 80)
        lines.append(line)
    return "\n".join(lines) + "\n"


CASES = [
    {"name": f"{size}, {option}, line {line}", "set": command, "line": line, "sizes": steps}
    for size, steps in SIZES.items() for option, command in OPTIONS.items() for line in (50, 14)
]


def run(binary: Path, tmp: Path) -> dict:
    driver, marks, sample, out = tmp / "driver.lua", tmp / "marks.lua", tmp / "text", tmp / "out.json"
    driver.write_text(DRIVER, encoding="utf-8")
    marks.write_text(MARKS, encoding="utf-8")
    sample.write_text(text(), encoding="utf-8")
    env = editor_env(binary, tmp, OUT=str(out), TEXT=str(sample), MARKS=str(marks), CASES=json.dumps(CASES), EDITOR_UNDER_TEST=str(binary))
    # A job of nvim does not inherit VIMRUNTIME; without its runtime the editor starts with an error.
    env["RUNTIME"] = env.pop("VIMRUNTIME", None) or str(ORACLE.parents[1] / "share/nvim/runtime")
    subprocess.run(
        [str(ORACLE), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(driver)],
        env=env, cwd=tmp, timeout=600, check=False, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    result = json.loads(out.read_text(encoding="utf-8")) if out.exists() else {"screens": [], "error": "no result"}
    return {"error": result.get("error"), "screens": {screen["name"]: screen for screen in result["screens"]}}


def difference(name: str, what: str, got: dict, want: dict) -> str:
    """The cursor and the first row that are not the same."""
    parts = [f"cursor {(got['row'], got['col'])} and {(want['row'], want['col'])}"]
    rows = [(i, a, b) for i, (a, b) in enumerate(zip_longest(got["lines"], want["lines"])) if a != b]
    if rows:
        parts.append(f"{len(rows)} rows differ, row {rows[0][0]}: {rows[0][1]!r} and {rows[0][2]!r}")
    return f"{name}: {what}: {'; '.join(parts)}"


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="resize-") as d, ThreadPoolExecutor() as pool:
        homes = [Path(d).resolve() / name for name in ("rvi", "nvim")]
        for home in homes:
            home.mkdir()
        got, want = pool.map(run, (rvi, ORACLE), homes)
    failures = [f"{who}: {result['error']}" for who, result in (("rvi", got), ("nvim", want)) if result["error"]]
    for name, expected in want["screens"].items():
        screen = got["screens"].get(name)
        if screen is None:
            failures.append(f"{name}: no screen")
        elif screen["resized"] != screen["redrawn"]:
            failures.append(difference(name, "after the resize and after CTRL-L", screen["resized"], screen["redrawn"]))
        elif screen["redrawn"] != expected["redrawn"]:
            failures.append(difference(name, "rvi and nvim", screen["redrawn"], expected["redrawn"]))
    print("\n".join(f"FAIL {failure}" for failure in failures[:8]))
    print(f"tui_resize_wrap_parity: {len(want['screens'])} sizes, {len(failures)} failures")
    return int(bool(failures))


if __name__ == "__main__":
    sys.exit(main())
