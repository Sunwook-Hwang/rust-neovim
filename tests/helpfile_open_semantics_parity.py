#!/usr/bin/env python3
"""#108: ':help' checks 'helpfile' the way nvim 0.12.6 does: os_fopen(p_hf, "rb") then fclose.

So a directory (open(2) succeeds) still opens help, while a missing or unreadable file reports
'Help file "..." not found' and opens nothing. RS-249 replaced the open with a stat that wanted
a regular file. Usage: helpfile_open_semantics_parity.py RVIM [NVIM_ORACLE]
"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

CASE = r"""
local root = vim.uv.cwd()
local out = {}
local function probe(name, hf)
  vim.cmd('silent! helpclose')
  vim.cmd('silent! only')
  vim.o.helpfile = hf
  vim.v.errmsg = ''
  local msg = vim.api.nvim_exec2('help window', { output = true }).output
  out[#out + 1] = { name, vim.fn.winnr('$'), vim.bo.buftype, vim.fn.expand('%:t'),
    (msg:gsub(vim.pesc(root), '<root>')) }
end
probe('directory', root .. '/helpdir')
probe('regular file', root .. '/help.txt')
probe('missing', root .. '/missing.txt')
probe('unreadable', root .. '/secret.txt')
probe('empty', '')
io.stdout:write(vim.json.encode(out))
"""

EXPECTED = [
    ["directory", 2, "help", "windows.txt", ""],
    ["regular file", 2, "help", "windows.txt", ""],
    ["missing", 1, "", "", 'Help file "<root>/missing.txt" not found'],
    ["unreadable", 1, "", "", 'Help file "<root>/secret.txt" not found'],
    ["empty", 1, "", "", 'Help file "" not found'],
]


def run(binary: str):
    with tempfile.TemporaryDirectory(prefix="helpfile-") as tmp:
        tmp = os.path.realpath(tmp)
        Path(tmp, "helpdir").mkdir()
        Path(tmp, "help.txt").write_text("help\n")
        secret = Path(tmp, "secret.txt")
        secret.write_text("x\n")
        secret.chmod(0)
        Path(tmp, "case.lua").write_text(CASE)
        env = editor_env(binary)
        runtime = Path(binary).resolve().parent.parent / "runtime"
        if (runtime / "doc" / "tags").exists():
            env["VIMRUNTIME"] = str(runtime)  # build tree: help tags live in build/reovim/runtime
        try:
            r = subprocess.run([binary, "--clean", "--headless", "-i", "NONE", "-n", "-l", "case.lua"],
                               cwd=tmp, env=env, capture_output=True, text=True, timeout=30,
                               stdin=subprocess.DEVNULL)
        finally:
            secret.chmod(0o600)
        try:
            return json.loads(r.stdout)
        except ValueError:
            return f"<no json rc={r.returncode} out={r.stdout[:300]!r} err={r.stderr[:300]!r}>"


def main() -> int:
    rvim = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim")
    expected = EXPECTED if os.geteuid() != 0 else [e for e in EXPECTED if e[0] != "unreadable"]
    got = run(rvim)
    if isinstance(got, list) and os.geteuid() == 0:
        got = [g for g in got if g[0] != "unreadable"]
    ok = got == expected
    print(f"[{'OK' if ok else 'FAIL'}] rvim 'helpfile' open semantics: {got}")
    if len(sys.argv) > 2 and Path(sys.argv[2]).exists():
        want = run(sys.argv[2])
        if isinstance(want, list) and os.geteuid() == 0:
            want = [w for w in want if w[0] != "unreadable"]
        same = want == expected
        print(f"[{'OK' if same else 'FAIL'}] nvim oracle matches the expectation" + ("" if same else f": {want}"))
        ok = ok and same
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
