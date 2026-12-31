#!/usr/bin/env python3
"""#116: searchcount() inside on_bytes sees the text that on_bytes already sees, like nvim 0.12.6.

on_bytes runs after the text changed but before changedtick is bumped. A search index keyed only
on changedtick would return the count of the old text there. Covers nvim_buf_set_text,
nvim_buf_set_lines, Normal r, Normal insert, :s over several lines, an edit that changes nothing
in the count, and the count after each edit. Usage: searchcount_on_bytes_fresh_parity.py RVIM [NVIM]
"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

CASE = r"""
local a, f = vim.api, vim.fn
local out = {}
local flags = { recompute = 1, maxcount = 0, timeout = 0 }
local function case(label, lines, edit)
  local b = a.nvim_create_buf(true, false)
  a.nvim_set_current_buf(b)
  a.nvim_buf_set_lines(b, 0, -1, true, lines)
  a.nvim_win_set_cursor(0, { 1, 0 })
  f.setreg('/', 'cat')
  local seen = { label, f.searchcount(flags).total }
  local cb = true
  a.nvim_buf_attach(b, false, { on_bytes = function()
    if not cb then return true end
    seen[#seen + 1] = f.getline(1) .. '=' .. f.searchcount(flags).total
  end })
  edit(b)
  cb = false
  seen[#seen + 1] = f.searchcount(flags).total
  out[#out + 1] = table.concat(seen, '|')
end
case('set_text', { 'cat and dog', 'dog', 'cat' }, function(b) a.nvim_buf_set_text(b, 0, 0, 0, 3, { 'dog' }) end)
case('set_text_add', { 'dog and dog', 'cat' }, function(b) a.nvim_buf_set_text(b, 0, 0, 0, 3, { 'cat' }) end)
case('set_lines', { 'cat', 'cat cat', 'dog' }, function(b) a.nvim_buf_set_lines(b, 1, 2, true, { 'dog' }) end)
case('normal_r', { 'cat cat', 'cat' }, function() vim.cmd('normal! rb') end)
case('normal_insert', { 'at', 'cat' }, function() vim.cmd('normal! ic') end)
case('substitute', { 'cat', 'cat', 'cat cat' }, function() vim.cmd('%s/cat/dog/') end)
case('unrelated', { 'cat', 'dog' }, function(b) a.nvim_buf_set_text(b, 1, 0, 1, 3, { 'cow' }) end)
io.stdout:write(vim.json.encode(out))
"""

EXPECTED = json.loads(r"""["set_text|2|dog and dog=1|1", "set_text_add|1|cat and dog=2|2", "set_lines|3|cat=1|1", "normal_r|3|bat cat=2|2", "normal_insert|1|cat=2|2", "substitute|4|dog=3|dog=2|dog=1|1", "unrelated|1|cat=1|1"]""")


def run(binary: str):
    with tempfile.TemporaryDirectory(prefix="searchcount-on-bytes-") as tmp:
        Path(tmp, "case.lua").write_text(CASE)
        r = subprocess.run([binary, "--clean", "--headless", "-i", "NONE", "-n", "-l", "case.lua"], env=editor_env(binary), cwd=tmp,
                           capture_output=True, text=True, timeout=30, stdin=subprocess.DEVNULL)
        try:
            return json.loads(r.stdout)
        except ValueError:
            return f"<no json rc={r.returncode} out={r.stdout[:300]!r} err={r.stderr[:300]!r}>"


def main() -> int:
    rvim = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim")
    got = run(rvim)
    ok = got == EXPECTED
    print(f"[{'OK' if ok else 'FAIL'}] rvim searchcount in on_bytes: {got}")
    if len(sys.argv) > 2 and Path(sys.argv[2]).exists():
        want = run(sys.argv[2])
        same = want == EXPECTED
        print(f"[{'OK' if same else 'FAIL'}] nvim oracle matches the expectation" + ("" if same else f": {want}"))
        ok = ok and same
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
