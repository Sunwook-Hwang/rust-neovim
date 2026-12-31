#!/usr/bin/env python3
"""Code of 'statuscolumn' that moves the cursor while the window is drawn.

The virtual column that the ruler shows behind that redraw is the one of nvim: it is settled at each
piece in which a long line is drawn, so it depends on the row whose code moved the cursor.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local fn, cmd, out = vim.fn, vim.cmd, {}
for _, kind in ipairs { 'short', 'long', 'wide' } do for lines = 9, 15 do for _, dy in ipairs { 'lastline', '' } do for _, once in ipairs { true, false } do for call = 1, 16 do
  cmd('silent! %bwipe! | set all& noswapfile columns=20 laststatus=2 ruler | let @/=""')
  vim.o.lines, vim.o.display = lines, dy
  local text = { 'line 1', ('LONG_LINE_WRAPS_ '):rep(kind == 'long' and 12 or 6), 'line 3', kind == 'short' and 'line 4' or '\tline 4', 'line 5', kind == 'wide' and ('한글'):rep(20) or 'line 6', 'line 7', '', 'line 9' }
  for i = 10, 40 do text[i] = i % 6 == 0 and ('word' .. i .. ' '):rep(12) or ('  '):rep(i % 3) .. 'line ' .. i end
  vim.api.nvim_buf_set_lines(0, 0, -1, true, text)
  local calls, busy = 0, false
  function _G.Move()
    calls = calls + 1
    if not busy and (calls == call or calls < call and not once) then busy = true fn.search('9') busy = false end
    return ''
  end
  cmd('normal! gg') cmd('redraw')
  vim.wo.statuscolumn = '%{v:lua.Move()}%l ' cmd('redraw!')
  local rows = {}
  for r = 1, lines do rows[r] = '' for c = 1, 20 do rows[r] = rows[r] .. fn.screenstring(r, c) end end
  out[#out + 1] = table.concat({ kind, lines, dy, tostring(once), call }, ' ') .. ': ' .. table.concat({ calls, fn.line('.'), fn.line('w0'), fn.line('w$'), table.concat(rows, '/') }, ' ')
end end end end end
fn.writefile(out, 'result') cmd('qa!')
"""


def run(binary: str) -> list[str]:
    with tempfile.TemporaryDirectory() as folder:
        home = Path(folder).resolve()
        (home / "s.lua").write_text(SCRIPT)
        command = [binary, "--clean", "--headless", "-n", "-i", "NONE", "-S", "s.lua"]
        subprocess.run(command, env=editor_env(binary, home), cwd=home, stdin=subprocess.DEVNULL, capture_output=True, timeout=300)
        return (home / "result").read_text().splitlines()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary")
    ours, theirs = run(str(Path(parser.parse_args().binary).absolute())), run(str(oracle_path()))
    failed = [pair for pair in zip(theirs, ours) if pair[0] != pair[1]]
    for want, got in failed[:8]:
        print(f"FAIL\n  nvim {want[-150:]}\n  rvim {got[-150:]}")
    print(f"{len(theirs)} cases, {len(failed)} differ")
    return 1 if failed or len(ours) != len(theirs) else 0


if __name__ == "__main__":
    sys.exit(main())
