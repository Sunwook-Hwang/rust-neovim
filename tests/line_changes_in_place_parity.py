#!/usr/bin/env python3
"""Changes that keep the length of a line are made in the line itself, also right after a lookup of a byte offset.

The lookup locks the block of another line and leaves the line in the cache: a change that then looked for its line in the
locked block was lost when the line was the first one of its block. Every line of a buffer with many blocks is changed by
`~`, `r`, `gU`, CTRL-A and others, with and without a listener for bytes, with nvim_buf_get_offset() in between, and undone; the text,
the events and the byte offsets are those of nvim 0.12.6.

usage: line_changes_in_place_parity.py <binary>
"""

import os
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env

ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
SCRIPT = r"""
-- Changes in place on every line around the borders of the data blocks, with lookups of byte offsets in between.
local out = {}
local function sum() return vim.fn.sha256(table.concat(vim.api.nvim_buf_get_lines(0, 0, -1, false), '\n')) end
local function fill(n, len) vim.cmd('enew!'); local t = {}; for i = 1, n do t[i] = ('line%04d'):format(i) .. ('abcdefghij'):rep(math.floor(len / 10)) end; vim.api.nvim_buf_set_lines(0, 0, -1, false, t) end
for _, listen in ipairs { false, true } do
  for _, keys in ipairs { '~~', 'rx', 'gUU', 'g~w', 'g??', '3l~', '5rz', 'Vu', '\\<C-a>', 'lrxlrx', '~u~' } do
    fill(300, 40)
    local seen = 0
    if listen then vim.api.nvim_buf_attach(0, false, { on_bytes = function(_, _, _, r, c, b, _, _, ol, _, _, nl) seen = (seen * 31 + r * 7 + c + b * 3 + ol + nl) % 1000003 end }) end
    for lnum = 1, 300 do
      vim.cmd(('call cursor(%d, 1) | exe "normal! %s"'):format(lnum, keys))
      if lnum % 3 == 0 and vim.api.nvim_buf_line_count(0) > 4 then vim.api.nvim_buf_get_offset(0, 4) end
      if lnum % 7 == 0 then vim.cmd('normal! ~') end
    end
    out[#out + 1] = ('%s %s %s %d %d'):format(tostring(listen), keys, sum(), seen, vim.fn.line2byte(300))
    vim.cmd('silent! normal! 100u'); out[#out + 1] = sum()
  end
end
io.write(table.concat(out, '\n'), '\n')
"""


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as home:
        script = Path(home, "changes.lua")
        script.write_text(SCRIPT)
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-l", script],
            env=editor_env(binary, home), cwd=home, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=120,
        )
    return [*done.stdout.splitlines(), f"exit {done.returncode} {done.stderr[-300:]}"]


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    with ThreadPoolExecutor(2) as pool:
        actual, expected = pool.map(run, (Path(sys.argv[1]).resolve(), ORACLE))
    wrong = [f"editor {a!r}\noracle {e!r}" for a, e in zip(actual, expected) if a != e]
    if len(actual) != len(expected):
        wrong.append(f"{len(actual)} lines instead of {len(expected)}: {actual[-1]!r}")
    print("\n".join(wrong[:12]))
    print(f"{'FAIL' if wrong else 'PASS'} {len(expected)} states, {len(wrong)} wrong")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
