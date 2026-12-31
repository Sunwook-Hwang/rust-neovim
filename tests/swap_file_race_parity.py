#!/usr/bin/env python3
"""Editors that look for a swap file name at the same moment all get one.

An editor picks the first free name in the swap directory and then creates it. When another editor
created that name in between, the editor went on to the next entry of 'directory', and with only one
entry it stayed without a swap file and said E303 or E300. nvim does that too, only less often than an
editor that starts faster. Now the next name of the same directory is taken.

The editors start and then wait for one clock time, so on the old code most rounds failed. The second
part compares the errors about a swap directory that cannot be made with those of nvim.

argv: rvim [nvim]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
import time
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROUNDS, EDITORS = 20, 3
RACE = r"""
local at = tonumber(vim.env.AT)
vim.opt.shortmess:append('A')
while true do
  local s, u = vim.uv.gettimeofday()
  if s + u / 1e6 >= at then break end
end
local ok, err = pcall(vim.cmd, vim.env.DO)
io.stdout:write(vim.fn.fnamemodify(vim.fn.swapname('%'), ':t'), '\t', ok and '' or err, '\n')
-- Keep the name until the others have theirs.
vim.fn.writefile({}, 'done.' .. vim.fn.getpid())
vim.wait(20000, function() return #vim.fn.glob('done.*', true, true) == tonumber(vim.env.EDITORS) end, 5)
vim.cmd('qa!')
"""
ERRORS = r"""
local top = vim.uv.cwd()
for _, dir in ipairs({ 'no/a/b', 'file/x', 'file', 'file//', 'new/a//', 'new/b/c', 'no/a,T/no/b', 'no/a,T/new/d' }) do
  vim.cmd('enew!')
  vim.o.directory = top .. '/' .. dir:gsub('T', top)
  local _, err = pcall(vim.cmd, 'silent put =1|preserve')
  local name = vim.fn.swapname('%')
  io.stdout:write(dir, '\t', (tostring(err):gsub('^.-E', 'E', 1):gsub(vim.pesc(top), 'TOP')), '\t', #name > 0 and 'swap' or 'none', '\n')
end
vim.cmd('qa!')
"""


def start(binary: str, home: Path, stderr: int = subprocess.STDOUT, **extra: str) -> subprocess.Popen:
    return subprocess.Popen(
        [binary, "--clean", "-i", "NONE", "--headless", "-S", "t.lua"],
        cwd=home, env=editor_env(binary, home, **extra), stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE, stderr=stderr, text=True, errors="replace",
    )  # fmt: skip


def race(binary: str, command: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "t.lua").write_text(RACE)
        (home / "a.txt").write_text("text\n")
        at = str(time.time() + 0.4)
        editors = [start(binary, home, AT=at, DO=command, EDITORS=str(EDITORS)) for _ in range(EDITORS)]
        return [editor.communicate(timeout=60)[0].strip("\n") for editor in editors]


def errors(binary: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "t.lua").write_text(ERRORS)
        (home / "file").write_text("")
        (home / "no").mkdir(mode=0o555)
        try:  # the temporary directory can only be removed again when it is writable
            return start(binary, home, subprocess.DEVNULL).communicate(timeout=60)[0].splitlines()
        finally:
            (home / "no").chmod(0o755)


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    failures = 0
    for command in ("silent put =1|preserve", "silent edit a.txt"):
        for _ in range(ROUNDS):
            told = race(rvim, command)
            names = {line.split("\t")[0] for line in told}
            if len(names) != EDITORS or "" in names or any(line.split("\t", 1)[1:] != [""] for line in told):
                failures += 1
                print(f"FAIL {command!r}: {told}")
    got, want = errors(rvim), errors(str(oracle_path()))
    assert len(want) == 8, want
    for ours, theirs in zip(got, want, strict=True):
        if ours != theirs:
            failures += 1
            print(f"FAIL rvim {ours}\n     nvim {theirs}")
    print(f"swap file race: {2 * ROUNDS} rounds of {EDITORS} editors, {len(want)} errors, {failures} failures")
    return failures != 0


if __name__ == "__main__":
    sys.exit(main())
