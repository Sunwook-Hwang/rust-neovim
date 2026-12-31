#!/usr/bin/env python3
"""A character that 'fileencoding' cannot hold: the line named by the message and the bytes written, as nvim 0.12.6.

nvim counts the lines from the last block it wrote, so the number depends on the block size and, with
'fileformat' mac, is far off. Every case writes the same text with one bad character in some line.

Usage: write_conversion_error_line_parity.py [rvi-binary]
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, pinned_nvim, same_directory

ROOT = Path(__file__).resolve().parents[1]
CASES = r"""
vim.o.swapfile = false
vim.opt.cpoptions:remove({'F', 'A'})
local out = io.open('results', 'w')
local function lines(kind, count)
  local text = {}
  for i = 1, count do
    text[i] = kind == 'short' and 'line ' .. i or kind == 'empty' and '' or kind == 'long' and ('x'):rep(i % 7 * 3000 + i)
      or kind == 'returns' and 'a\rb\r' .. i or kind == 'nuls' and 'a\nb' .. i or kind == 'wide' and ('é'):rep(i % 50) .. i
  end
  return text
end
local function write(case, bad)
  for _, at in ipairs(bad) do
    vim.api.nvim_buf_set_lines(0, at - 1, at, true, {vim.api.nvim_buf_get_lines(0, at - 1, at, true)[1] .. '한'})
  end
  for _, bang in ipairs({'', '!'}) do
    for _, range in ipairs({'', '2,$', '1,' .. math.min(2990, vim.fn.line('$') - 1)}) do
      vim.fn.delete('o')
      local ok, said = pcall(vim.api.nvim_exec2, range .. 'write' .. bang .. ' ++enc=' .. case[3] .. ' ++ff=' .. case[2] .. ' o', {output = true})
      local written = io.open('o', 'rb')
      out:write(vim.json.encode({case, bad, bang, range, ok and said.output or said, vim.v.errmsg,
        written and vim.fn.sha256(written:read('a')) or 'no file'}), '\n')
      if written then written:close() end
      vim.v.errmsg = ''
    end
  end
end
for _, shape in ipairs({{'short', 4000}, {'empty', 9000}, {'long', 40}, {'returns', 3000}, {'nuls', 3000}, {'wide', 2000}}) do
  for _, format in ipairs({'unix', 'dos', 'mac'}) do
    for _, encoding in ipairs({'latin1', 'cp1251', 'euc-jp', 'ucs-2', 'utf-16le', 'ucs-4', 'utf-8'}) do
      local count = shape[2]
      for _, bad in ipairs({{}, {1}, {math.floor(count * 0.75)}, {count}, {math.floor(count / 3), count - 1}}) do
        vim.cmd('enew!')
        vim.o.bomb = #bad == 2
        vim.o.fixeol, vim.o.eol = #bad < 2, #bad < 2
        vim.api.nvim_buf_set_lines(0, 0, -1, true, lines(shape[1], count))
        write({shape[1], format, encoding}, bad)
      end
    end
  end
end
out:close()
"""


def run(binary: Path) -> list:
    with same_directory() as home:
        (home / "cases.lua").write_text(CASES, encoding="utf-8")
        command = [str(binary), "--clean", "--headless", "-n", "-i", "NONE", "-c", "luafile cases.lua", "-c", "qa!"]
        done = subprocess.run(command, cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
                              capture_output=True, text=True, timeout=600)
        results = home / "results"
        assert done.returncode == 0 and results.exists(), (binary, done.returncode, done.stderr[-600:])
        return [json.loads(line) for line in results.read_text(encoding="utf-8").splitlines()]


def main() -> None:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    want, got = run(Path(pinned_nvim())), run(rvi)
    assert len(want) == len(got) > 1000 and any("in line" in str(case) for case in want), (len(want), len(got))
    bad = [(w[:4], g[4:], w[4:]) for g, w in zip(got, want) if g != w]
    for case, mine, theirs in bad[:8]:
        print(f"{case}\n  rvim {mine}\n  nvim {theirs}")
    if bad:
        raise SystemExit(f"FAIL: {len(bad)} of {len(want)} writes differ from nvim")
    print(f"PASS: {len(want)} writes equal nvim")


if __name__ == "__main__":
    main()
