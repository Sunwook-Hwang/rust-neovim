#!/usr/bin/env python3
"""A listing of completions (CTRL-D) keeps no more memory than that of nvim 0.12.6 (#595).

What was shown stays for scrolling back, until the next message in the main loop. A listing is a piece of
text for each word and each gap. Each piece had memory of its own, 13 kB for a listing in place of the 5 of
nvim. Now the texts are in one vector.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local ffi = require('ffi')
local footprint = vim.uv.resident_set_memory
if ffi.os == 'OSX' then
  ffi.cdef 'int proc_pid_rusage(int pid, int flavor, void *buffer);'
  local usage = ffi.new('uint64_t[64]')
  footprint = function()
    ffi.C.proc_pid_rusage(vim.uv.os_getpid(), 4, usage)
    return tonumber(usage[9]) -- ri_phys_footprint
  end
end
for i = 1, 60 do io.open('file' .. i, 'w'):close() end
local keys = vim.api.nvim_replace_termcodes(':e file<C-d><Esc>', true, false, true)
local function rounds(n)
  for _ = 1, n do vim.api.nvim_feedkeys(keys, 'xt', false) end
  collectgarbage()
  return footprint()
end
local before = rounds(500)
vim.fn.writefile({ ('%d'):format((rounds(2500) - before) / 2500) }, 'kept')
vim.cmd('qa!')
"""


def kept(binary: str) -> int:
    """The bytes that one listing keeps."""
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "t.lua").write_text(SCRIPT)
        subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60, check=True,
        )  # fmt: skip
        return int((home / "kept").read_text())


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    ours, theirs = kept(rvim), kept(str(oracle_path()))
    passed = ours <= theirs
    print(f"{'PASS' if passed else 'FAIL'}: a listing keeps {ours} bytes, that of nvim {theirs}")
    return not passed


if __name__ == "__main__":
    sys.exit(main())
