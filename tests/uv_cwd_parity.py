#!/usr/bin/env python3
"""vim.uv.cwd() / vim.fn.getcwd() match nvim 0.12.6 on the uv_cwd edge cases, incl. errors.

The uv_cwd port writes straight into the caller's buffer like libuv (no zero-filled scratch copy).
Covers '/', a trailing-slash-free normal dir, a ~830-byte cwd (portable: macOS PATH_MAX is 1024),
a deleted cwd (ENOENT), and the #94 repro (0-arg getcwd() reads the real process cwd after the
:lcd directory is renamed). Usage: uv_cwd_parity.py RVIM [NVIM_ORACLE]
"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

CASE = r"""
local uv, f = vim.uv, vim.fn
local root = uv.cwd()
local out = {}
local function rel(p) return type(p) == 'string' and (p:gsub('^' .. vim.pesc(root), '<root>')) or p end
local function rec(name, fn)
  local r = { pcall(fn) }
  for i = 2, #r do r[i] = rel(r[i]) end
  out[#out + 1] = { name, r }
end
rec('cwd', function() return uv.cwd(), f.getcwd() end)
vim.cmd.cd('/')
rec('root', function() return uv.cwd(), f.getcwd() end)
vim.cmd.cd(root)
local long = root .. '/' .. string.rep('d', 200)
local deep = long
for _ = 1, 3 do deep = deep .. '/' .. string.rep('e', 200) end
vim.cmd.cd(vim.fn.fnameescape(deep))
rec('long', function() local c, e, n = uv.cwd(); return c and #c - #root or c, e, n, #f.getcwd() - #root end)
vim.cmd.cd(root)
vim.cmd.cd('gone')
assert(uv.fs_rmdir(root .. '/gone'))
rec('deleted', function() return uv.cwd() end)
rec('deleted getcwd', function() return f.getcwd() end)
vim.cmd.cd(root)
vim.cmd.lcd('before')
assert(uv.fs_rename(root .. '/before', root .. '/after'))
rec('94', function() return f.getcwd(), f.getcwd(0), uv.cwd() end)
-- exactly 4096 bytes, reached by relative chdir (absolute paths that long fail on Darwin)
assert(uv.chdir(root))
local size = #root
while 4096 - size > 201 do
  local leaf = string.rep('m', 200)
  assert(uv.fs_mkdir(leaf, 448))
  assert(uv.chdir(leaf))
  size = size + 201
end
local leaf = string.rep('n', 4096 - size - 1)
assert(uv.fs_mkdir(leaf, 448))
assert(uv.chdir(leaf))
rec('4096', function() return uv.cwd() end)
-- the same with a folder above that cannot be read: who gives up at PATH_MAX never comes that far
assert(uv.fs_chmod(root .. '/' .. string.rep('m', 200), 73))
rec('4096 below unreadable', function() return uv.cwd() end)
rec('4096 getcwd', function() return f.getcwd() end)
assert(uv.fs_chmod(root .. '/' .. string.rep('m', 200), 448))
assert(uv.chdir(root))
io.stdout:write(vim.json.encode(out))
"""

EXPECTED = json.loads(r"""[["cwd", [true, "<root>", "<root>"]], ["root", [true, "/", "/"]], ["long", [true, 804, null, null, 804]], ["deleted", [true, null, "ENOENT: no such file or directory", "ENOENT"]], ["deleted getcwd", [true, ""]], ["94", [true, "<root>/after", "<root>/before", "<root>/after"]]]""")

# A 4096-byte cwd is over Darwin's PATH_MAX (1024): libuv's scratch buffer is 1 + PATH_MAX, so
# 0.12.6 reports ERANGE. On Linux (PATH_MAX 4096) the result differs and is checked only by the
# live oracle (argv[2]).
if sys.platform == "darwin":
    EXPECTED.append(json.loads(r"""["4096", [true, null, "ERANGE: result too large", "ERANGE"]]"""))
    EXPECTED.append(json.loads(r"""["4096 below unreadable", [true, null, "ERANGE: result too large", "ERANGE"]]"""))
    EXPECTED.append(["4096 getcwd", [True, ""]])


def run(binary: str):
    with tempfile.TemporaryDirectory(prefix="uvcwd-") as tmp:
        root = Path(os.path.realpath(tmp))
        (root / "before").mkdir()
        (root / "gone").mkdir()
        deep = root / ("d" * 200)
        for _ in range(3):
            deep = deep / ("e" * 200)
        os.makedirs(deep)
        (root / "case.lua").write_text(CASE)
        r = subprocess.run([binary, "--clean", "--headless", "-i", "NONE", "-n", "-l", "case.lua"],
                           env=editor_env(binary), cwd=root, capture_output=True, text=True, timeout=30, stdin=subprocess.DEVNULL)
        try:
            return json.loads(r.stdout)
        except ValueError:
            return f"<no json rc={r.returncode} out={r.stdout[:300]!r} err={r.stderr[:300]!r}>"


def main() -> int:
    rvim = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim")
    got = run(rvim)
    if sys.platform != "darwin" and isinstance(got, list):
        got = got[:-3]
    ok = got == EXPECTED
    print(f"[{'OK' if ok else 'FAIL'}] rvim uv_cwd parity: {got}")
    if len(sys.argv) > 2 and Path(sys.argv[2]).exists():
        want = run(sys.argv[2])
        if sys.platform != "darwin" and isinstance(want, list) and isinstance(run(rvim), list):
            same = want == run(rvim)
        else:
            same = want == EXPECTED
        print(f"[{'OK' if same else 'FAIL'}] nvim oracle matches the expectation" + ("" if same else f": {want}"))
        ok = ok and same
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
