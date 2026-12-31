#!/usr/bin/env python3
"""Insert-mode cursor keys from a column inside a character end in nvim's column (#606).

<Right> skipped the whole of a character with composing ones when the cursor was inside its bytes.
Every column of every line x every key: the cursor and the text after the next typed character.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

LUA = r"""
local api, fn = vim.api, vim.fn
local lines = { 'กำ x', 'e\204\129\204\128z 한\204\129b', '한글 日本', '👩‍💻👩‍💻 a', 'a\204\129', '\233\128 b\255', 'plain', 'لا لا' }
local keys = { '<Right>', '<Left>', '<S-Right>', '<C-Right>', '<S-Left>', '<C-Left>', '<Home>', '<End>',
  '<Del>', '<BS>', '<Right><Right>', '<Left><Right>', '<C-o>l', '<C-o>h', '<C-w>', '<Up>', '<Down>' }
local results, at = {}, nil
vim.keymap.set('i', '<F5>', function() at() end)
for _, options in ipairs { 'virtualedit= noarabicshape', 'virtualedit=all noarabicshape', 'virtualedit=onemore arabicshape', 'virtualedit= revins' } do
  vim.cmd('set revins& | set backspace=indent,eol,start whichwrap=b,s,[,] ' .. options)
  for _, line in ipairs(lines) do
    for col = 0, #line do
      for _, how in ipairs { 'cursor', 'win' } do
        for _, key in ipairs(keys) do
          api.nvim_buf_set_lines(0, 0, -1, true, { line, line, line })
          fn.cursor(2, 1)
          at = function()
            if how == 'cursor' then fn.cursor(2, col + 1) else api.nvim_win_set_cursor(0, { 2, col }) end
          end
          fn.feedkeys(vim.keycode('i<F5>' .. key .. '<Cmd>let g:c = getcurpos()<CR>Z<Esc>'), 'xt')
          local text = table.concat(api.nvim_buf_get_lines(0, 0, -1, true), '|')
          text = text:gsub('[^ -~]', function(byte) return ('<%02x>'):format(byte:byte()) end)
          results[#results + 1] = { options, how, key, line == '' and 0 or fn.index(lines, line), col, vim.g.c, text }
        end
      end
    end
  end
end
fn.writefile({ vim.json.encode(results) }, vim.env.OUT)
vim.cmd('qa!')
"""


def run(binary: Path, home: Path) -> list:
    home.mkdir()
    script, out = home / "case.lua", home / "out.json"
    script.write_text(LUA, encoding="utf-8")
    process = subprocess.run(
        [binary, "--headless", "--clean", "-n", "-i", "NONE", "-S", script],
        env=editor_env(binary, home, OUT=str(out)),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        timeout=120,
    )
    assert out.exists(), process.stderr.decode(errors="replace")[-2000:]
    return json.loads(out.read_text(encoding="utf-8"))


def main() -> None:
    with tempfile.TemporaryDirectory() as scratch:
        got = run(Path(sys.argv[1]).resolve(), Path(scratch) / "rvim")
        want = run(Path(pinned_nvim()), Path(scratch) / "nvim")
    assert len(got) == len(want) > 1000
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    for g, w in bad[:12]:
        print(f"{w[:5]}\n  rvim {g[5:]}\n  nvim {w[5:]}")
    if bad:
        raise SystemExit(f"FAIL: {len(bad)} of {len(want)} cases differ from nvim")
    print(f"PASS: {len(want)} cases equal nvim")


if __name__ == "__main__":
    main()
