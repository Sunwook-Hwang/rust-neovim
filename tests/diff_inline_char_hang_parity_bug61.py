#!/usr/bin/env python3
"""Regression for Bug #61: `:diffget` that removes a block with cached inline changes must not corrupt the heap.

`reovim_diffgetput` used to bitwise-copy (`ptr::read`) the diff `Block` before freeing it. The copy
aliased the block's owned `changes` Vec (filled by `diff_hlID()` with `inline:char`), so the buffer
was freed twice and the process spun at 100% CPU in mimalloc at exit. Compare with stock nvim.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_CAND = ROOT / "build" / "reovim-verify" / "bin" / "nvim"
BASE_CANDIDATES = [pinned_nvim()]
TIMEOUT = 10

SCRIPT = r"""
local out = {}
for _, flags in ipairs({ 'internal,filler,inline:char', 'internal,filler,inline:word' }) do
  vim.cmd('silent! tabonly! | only! | enew!')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'same', 'alpha beta', 'x', 'tail' })
  vim.cmd('diffthis'); local a = vim.api.nvim_get_current_buf()
  vim.cmd('vnew'); vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'same', 'alpha BETA', 'tail', 'extra' })
  vim.cmd('diffthis'); local b = vim.api.nvim_get_current_buf()
  vim.o.diffopt = flags
  vim.cmd('diffupdate')
  out[#out + 1] = tostring(vim.fn.diff_hlID(2, 7) ~= 0) .. ' ' .. vim.fn.diff_filler(3)
  vim.cmd('2'); vim.cmd('diffget ' .. a)
  out[#out + 1] = table.concat(vim.api.nvim_buf_get_lines(b, 0, -1, false), '|')
  vim.cmd('diffoff!')
  vim.api.nvim_buf_delete(a, { force = true }); vim.api.nvim_buf_delete(b, { force = true })
end
io.stdout:write(table.concat(out, '\n') .. '\n')
vim.cmd('qa!')
"""


def run(binary: Path, script: Path, cwd: str) -> tuple[int, str]:
    env = editor_env(binary) if binary != BASE else editor_env(binary)
    try:
        proc = subprocess.run(
            [str(binary), "--clean", "-i", "NONE", "--headless", "-l", str(script)],
            cwd=cwd,
            env=env,
            capture_output=True,
            text=True,
            timeout=TIMEOUT,
        )
    except subprocess.TimeoutExpired:
        return -1, f"timeout after {TIMEOUT}s"
    return proc.returncode, proc.stdout


def main() -> int:
    global BASE
    cand = Path(sys.argv[1]) if len(sys.argv) > 1 else DEFAULT_CAND
    if not cand.is_absolute():
        cand = ROOT / cand
    BASE = next((p for p in BASE_CANDIDATES if p.exists()), None)
    with tempfile.TemporaryDirectory() as tmp:
        script = Path(tmp) / "diffget_inline.lua"
        script.write_text(SCRIPT)
        rc, out = run(cand, script, tmp)
        if rc != 0:
            print(f"FAIL diff_inline_char_hang_bug61: candidate rc={rc} ({out.strip()})")
            return 1
        if BASE is not None:
            base_rc, base_out = run(BASE, script, tmp)
            if base_rc != 0 or base_out != out:
                print(f"FAIL diff_inline_char_hang_bug61: output differs\ncand={out!r}\nbase={base_out!r}")
                return 1
    print("PASS diff_inline_char_hang_bug61")
    return 0


BASE: Path | None = None

if __name__ == "__main__":
    sys.exit(main())
