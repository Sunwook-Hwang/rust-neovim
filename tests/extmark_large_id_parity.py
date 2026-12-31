#!/usr/bin/env python3
"""An extmark is found by its id also when that is 2147483648 or more.

The highest bit of the id was lost in the key of the lookup: the mark was there, but setting it again made
a second one and it could not be read or deleted by its id. A mark with an end has two such keys.
nvim leaves the highest bit out on both sides, so that ids that differ only there are the same mark.
Usage: extmark_large_id_parity.py [rvi-binary]
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))

SCRIPT = r"""
local api, out = vim.api, {}
local ns = api.nvim_create_namespace('large ids')
for _, id in ipairs({ 1, 2147483647, 2147483648, 3000000001, 4294967295 }) do
  for _, extra in ipairs({ {}, { end_row = 2, end_col = 1 }, { end_row = 40, end_col = 0, hl_group = 'Error' } }) do
    local lines = {}
    for i = 1, 60 do lines[i] = 'line ' .. i end
    api.nvim_buf_set_lines(0, 0, -1, true, lines)
    -- Enough marks around it for more than one node of the tree.
    for i = 10, 200 do api.nvim_buf_set_extmark(0, ns, i % 60, i % 5, { id = i }) end
    local function put(row, col)
      return api.nvim_buf_set_extmark(0, ns, row, col, vim.tbl_extend('force', { id = id }, extra))
    end
    local function look() return api.nvim_buf_get_extmark_by_id(0, ns, id, { details = true }) end
    local seen = { put(0, 0), look(), put(1, 2), look() }
    api.nvim_buf_set_text(0, 0, 0, 0, 3, { 'x', 'yz' })
    seen[#seen + 1] = look()
    api.nvim_buf_set_lines(0, 5, 45, true, {})
    seen[#seen + 1] = look()
    vim.cmd('silent undo')
    seen[#seen + 1] = look()
    seen[#seen + 1] = #api.nvim_buf_get_extmarks(0, ns, 0, -1, {})
    seen[#seen + 1] = api.nvim_buf_del_extmark(0, ns, id)
    seen[#seen + 1] = api.nvim_buf_del_extmark(0, ns, id)
    seen[#seen + 1] = look()
    seen[#seen + 1] = #api.nvim_buf_get_extmarks(0, ns, 0, -1, {})
    out[#out + 1] = { id, seen }
    api.nvim_buf_clear_namespace(0, ns, 0, -1)
  end
end
-- The highest bit of an id does not tell two marks apart, and does not count for the next free id.
for _, pair in ipairs({ { 5, 2147483653 }, { 2147483653, 5 }, { 2147483647, 4294967295 }, { 4294967295, 2147483647 }, { 2147483648, 7 } }) do
  local space = api.nvim_create_namespace('pair ' .. pair[1] .. ' ' .. pair[2])
  local seen = {}
  api.nvim_buf_set_lines(0, 0, -1, true, { 'a', 'b', 'c', 'd' })
  for i, id in ipairs(pair) do
    seen[#seen + 1] = api.nvim_buf_set_extmark(0, space, i, 0, { id = id })
    seen[#seen + 1] = api.nvim_buf_get_extmarks(0, space, 0, -1, {})
  end
  seen[#seen + 1] = api.nvim_buf_set_extmark(0, space, 3, 0, {})
  for _, id in ipairs(pair) do
    seen[#seen + 1] = api.nvim_buf_get_extmark_by_id(0, space, id, {})
    seen[#seen + 1] = api.nvim_buf_del_extmark(0, space, id)
  end
  seen[#seen + 1] = api.nvim_buf_get_extmarks(0, space, 0, -1, {})
  out[#out + 1] = { pair[2], seen }
end
vim.fn.writefile({ vim.json.encode(out) }, vim.env.ANSWERS)
vim.cmd('qall!')
"""


def ask(binary: Path) -> list | str:
    with tempfile.TemporaryDirectory(prefix="large-id-") as tmp:
        home = Path(tmp)
        (home / "t.lua").write_text(SCRIPT)
        env = editor_env(binary, home, ANSWERS=str(home / "answers"))
        run = subprocess.run([str(binary), "--headless", "--clean", "-n", "-i", "NONE", "-S", str(home / "t.lua"), "+cquit"],
                             env=env, cwd=home, capture_output=True, timeout=60)
        if not (home / "answers").exists():
            return f"ended with exit code {run.returncode}: {run.stderr[-300:].decode(errors='replace')}"
        return json.loads((home / "answers").read_text())


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    got, want = ask(binary), ask(ORACLE)
    if isinstance(got, str) or isinstance(want, str):
        print(f"FAIL rvim {got}\n  nvim {want}")
        return 1
    wrong = [pair for pair in zip(want, got, strict=True) if pair[0] != pair[1]]
    for expected, answer in wrong:
        print(f"FAIL id {expected[0]}\n  nvim {expected[1]}\n  rvim {answer[1]}")
    print(f"extmark_large_id_parity: {len(want) - len(wrong)}/{len(want)} pass")
    return int(bool(wrong))


if __name__ == "__main__":
    raise SystemExit(main())
