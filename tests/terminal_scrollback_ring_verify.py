#!/usr/bin/env python3
"""The :terminal scrollback ring (#688) behaves like C Neovim v0.12.5.

#688 replaced the scrollback row-pointer memmove with an O(1) ring buffer
(`reovim_term_sb_push`/`sb_pop`/`sb_clear` and `delete_dropped_rows`
in crates/ui/src/terminal/cells.rs). Its unit test checks a copy of the ring
logic. This test drives the real functions through `nvim_open_term`, with a
seeded random mix of operations:

- push: write lines (rows scroll into scrollback; a full ring drops its oldest row);
- pop: grow the window height (rows come back from scrollback);
- shrink the window height (many pushes at once);
- clear: `ESC [3J` (sb_clear);
- adjust: set 'scrollback' smaller or larger than the live row count
  (the shrink path deletes buffer lines, which a unit test cannot run);
- width changes, so popped rows are shorter or longer than the screen.

After every step it prints the buffer's line count and text. The pinned C
editor (build/baseline/bin/nvim) is the oracle: every rvi binary must print
byte-identical output.
"""
from pathlib import Path
import os
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
C_NVIM = ROOT / "build/baseline/bin/nvim"
RVI_BINARIES = [ROOT / "build/reovim/bin/nvim", ROOT / "target/release/rvi"]
STEPS = 160

PROBE = r"""
local steps = tonumber(_G.arg[1])
vim.o.lines = 30
vim.o.columns = 60
local buf = vim.api.nvim_create_buf(true, false)
vim.api.nvim_set_current_buf(buf)
vim.bo[buf].scrollback = 5
local chan = vim.api.nvim_open_term(buf, {})
vim.cmd('split')
local win = vim.api.nvim_get_current_win()

-- Deterministic LCG so C and rvi run the same sequence.
local seed = 12345
local function rand(n)
  seed = (seed * 1103515245 + 12345) % 2147483648
  return math.floor(seed / 65536) % n
end

local out = {}
local function dump(step, op)
  vim.wait(30)
  vim.cmd('redraw')
  vim.wait(30)
  local lines = vim.api.nvim_buf_get_lines(buf, 0, -1, false)
  out[#out + 1] = table.concat({ step, op, #lines, vim.bo[buf].scrollback,
    vim.api.nvim_win_get_height(win), vim.api.nvim_win_get_width(win) }, ' ')
  out[#out + 1] = table.concat(lines, '|')
end

local next_line = 1
for step = 1, steps do
  local r = rand(20)
  local op
  if r < 9 then
    local n = 1 + rand(25)
    local parts = {}
    for _ = 1, n do
      parts[#parts + 1] = ('L%d'):format(next_line) .. ('x'):rep(rand(50))
      next_line = next_line + 1
    end
    vim.api.nvim_chan_send(chan, table.concat(parts, '\r\n') .. '\r\n')
    op = 'push' .. n
  elseif r < 12 then
    local h = 3 + rand(22)
    vim.api.nvim_win_set_height(win, h)
    op = 'height' .. h
  elseif r < 13 then
    local w = 20 + rand(40)
    vim.api.nvim_win_set_width(win, w)
    op = 'width' .. w
  elseif r < 14 then
    vim.api.nvim_chan_send(chan, '\27[3J')
    op = 'clear'
  else
    local choices = { 1, 2, 5, 13, 64 }
    local sb = rand(6) == 5 and (1 + rand(40)) or choices[1 + rand(5)]
    vim.bo[buf].scrollback = sb
    op = 'scrollback' .. sb
  end
  dump(step, op)
end
io.stdout:write(table.concat(out, '\n') .. '\n')
"""


def run(binary: Path, probe: Path) -> str:
    env = editor_env(binary)
    result = subprocess.run(
        [str(binary), "--headless", "-u", "NONE", "-i", "NONE", "--noplugin", "-l", str(probe),
         str(STEPS)],
        env=env, capture_output=True, text=True, timeout=120,
    )
    assert result.returncode == 0, (binary, result.returncode, result.stderr)
    return result.stdout


def main() -> None:
    rvis = [b for b in RVI_BINARIES if b.is_file()]
    if not C_NVIM.is_file() or not rvis:
        if os.environ.get("REOVIM_C_BASELINE_OPTIONAL") == "1":
            print("terminal scrollback ring: skipped (missing C baseline or rvi binary)")
            return
        raise SystemExit(f"need {C_NVIM} (make baseline) and one of {RVI_BINARIES}")
    with tempfile.TemporaryDirectory() as tmp:
        probe = Path(tmp) / "probe.lua"
        probe.write_text(PROBE)
        expected = run(C_NVIM, probe)
        ops = expected.splitlines()[0::2]
        assert len(ops) == STEPS, len(ops)
        kinds = {op.split()[1].rstrip("0123456789") for op in ops}
        assert kinds == {"push", "height", "width", "clear", "scrollback"}, kinds
        for binary in rvis:
            got = run(binary, probe)
            if got != expected:
                for i, (a, b) in enumerate(zip(expected.splitlines(), got.splitlines())):
                    if a != b:
                        sys.stderr.write(f"first difference at output line {i + 1}\n"
                                         f"--- C\n{a}\n--- rvi {binary}\n{b}\n")
                        break
                raise SystemExit(f"terminal scrollback ring differs: {binary}")
    print(f"terminal scrollback ring: {STEPS} random push/pop/clear/adjust/resize steps "
          f"identical to C v0.12.5 ({', '.join(b.name for b in rvis)})")


if __name__ == "__main__":
    main()
