#!/usr/bin/env python3
"""The `++opt` arguments of :write, :edit, :read and :saveas in every order, as nvim 0.12.6.

Each value ends in a NUL that the command line gets while it is parsed, so a value that stands after
another one must still be found.

Usage: command_file_options_parity.py [rvi-binary]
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
local out = io.open('results', 'w')
local source = io.open('in', 'wb')
source:write('caf\xe9\r\nna\xefve\r\n')
source:close()
local values = {'++ff=dos', '++enc=latin1', '++bad=X', '++bin', '++p', '++edit', '++nobin', '++enc=utf-16le', '++ff=mac', '++enc=', '++ff=bogus'}
vim.api.nvim_create_autocmd({'BufWriteCmd', 'BufReadCmd', 'FileReadCmd'}, {pattern = '*.cmd', callback = function() vim.g.seen = vim.v.cmdarg end})
local function try(command)
  vim.cmd('silent! %bwipeout!')
  vim.api.nvim_buf_set_lines(0, 0, -1, true, {'caf\u{e9}', 'na\u{ef}ve'})
  vim.fn.delete('o')
  vim.g.seen, vim.v.errmsg = '', ''
  local ok, said = pcall(vim.api.nvim_exec2, command, {output = true})
  local written = io.open('o', 'rb')
  out:write(vim.json.encode({command, ok and said.output or said, vim.v.errmsg, vim.g.seen, vim.bo.fileencoding, vim.bo.fileformat, vim.bo.binary,
    vim.tbl_map(function(line) return {line:byte(1, -1)} end, vim.api.nvim_buf_get_lines(0, 0, -1, true)), written and {written:read('a'):byte(1, -1)} or 'no file'}), '\n')
  if written then written:close() end
end
for _, command in ipairs({'write! %s o', 'write! %s o.cmd', 'edit! %s in', 'read %s in', 'edit! %s in.cmd', 'read %s in.cmd', 'saveas! %s o'}) do
  for _, a in ipairs(values) do
    try(command:format(a))
    for _, b in ipairs(values) do
      try(command:format(a .. ' ' .. b))
    end
    try(command:format(a .. ' ++ff=unix ++enc=latin1'))
    try(command:format('++bad=keep ' .. a .. '  ++enc=cp1251'))
  end
end
out:close()
"""


def run(binary: Path) -> list:
    with same_directory() as home:
        (home / "cases.lua").write_text(CASES, encoding="utf-8")
        command = [str(binary), "--clean", "--headless", "-n", "-i", "NONE", "-c", "luafile cases.lua", "-c", "qa!"]
        done = subprocess.run(command, cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
                              capture_output=True, text=True, timeout=300)
        results = home / "results"
        assert done.returncode == 0 and results.exists(), (binary, done.returncode, done.stderr[-600:])
        return [json.loads(line) for line in results.read_text(encoding="utf-8").splitlines()]


def main() -> None:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    want, got = run(Path(pinned_nvim())), run(rvi)
    assert len(want) == len(got) > 900, (len(want), len(got))
    bad = [(w[0], g[1:], w[1:]) for g, w in zip(got, want) if g != w]
    for case, mine, theirs in bad[:8]:
        print(f"{case}\n  rvim {mine}\n  nvim {theirs}")
    if bad:
        raise SystemExit(f"FAIL: {len(bad)} of {len(want)} commands differ from nvim")
    print(f"PASS: {len(want)} commands equal nvim")


if __name__ == "__main__":
    main()
