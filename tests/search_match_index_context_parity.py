#!/usr/bin/env python3
"""A warm search index must honor regex options and searchcount's scan limit."""

import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
PROBE = r"""
local a, f = vim.api, vim.fn
local result = {jumps = {}, counts = {}}
local cpo = vim.o.cpoptions:gsub('l', '')
local function sc(limit)
  return f.searchcount({recompute = 1, maxcount = limit, timeout = 0})
end
local function jump()
  vim.cmd('normal! gg0n')
  return {f.line('.'), f.col('.'), f.getline('.')}
end

a.nvim_buf_set_lines(0, 0, -1, false, {'start', 'tCD', '\tCD', 'other'})
vim.o.cpoptions = cpo
f.setreg('/', [[[\t]CD]])
sc(0)
vim.o.cpoptions = cpo .. 'l'
result.jumps[1] = jump()
sc(0)
vim.o.cpoptions = cpo
result.jumps[2] = jump()

a.nvim_buf_set_lines(0, 0, -1, false, {'start', 'a x a a', 'other'})
f.setreg('/', 'a')
for _, col in ipairs({0, 2, 4, 6}) do
  a.nvim_win_set_cursor(0, {2, col})
  local all = sc(0)
  local limited = sc(1)
  result.counts[#result.counts + 1] = {
    all.exact_match, limited.exact_match, limited.current, limited.total, limited.incomplete,
  }
end
io.write(vim.json.encode(result) .. '\n')
"""


def run(binary: Path, script: Path, runtime: Path | None) -> dict:
    env = editor_env(str(binary.resolve()))
    if runtime:
        env["VIMRUNTIME"] = str(runtime)
    result = subprocess.run(
        [str(binary.resolve()), "--headless", "--clean", "-i", "NONE", "-n", "-l", str(script)],
        env=env, capture_output=True, text=True, timeout=30,
    )
    assert result.returncode == 0, f"{binary}: {result.stdout}\n{result.stderr}"
    return json.loads(result.stdout)


def main() -> None:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim")
    expected = {"jumps": [[2, 1, "tCD"], [3, 1, "\tCD"]],
                "counts": [[1, 1, 2, 2, 2], [0, 0, 2, 2, 2], [1, 0, 2, 2, 2], [1, 0, 2, 2, 2]]}
    with TemporaryDirectory(prefix="search-index-context-") as tmp:
        script = Path(tmp) / "probe.lua"
        script.write_text(PROBE, encoding="utf-8")
        if ORACLE.is_file():
            want = run(ORACLE, script, None)
            assert want == expected, f"Neovim 0.12.6: {want!r} != {expected!r}"
        got = run(binary, script, ROOT / "runtime")
        assert got == expected, f"MatchIndex: {got!r} != {expected!r}"
    print("search_match_index_context_parity: repeat search and limited counts match Neovim 0.12.6")


if __name__ == "__main__":
    main()
