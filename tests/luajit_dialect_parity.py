#!/usr/bin/env python3
"""#122: rvim links the LuaJIT pinned by Neovim 0.12.6, so Lua parses exactly as in 0.12.6.

A newer LuaJIT (Homebrew's) accepts `!=` and `+=`, which 0.12.6 rejects with E5107. Asserts
jit.version and the parse result of each dialect probe through `:lua`, `load()` and `luaeval()`.
Usage: luajit_dialect_parity.py RVIM [NVIM_ORACLE]
"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

CASE = r"""
local out = { 'version:' .. jit.version }
for _, src in ipairs({
  'vim.g.dialect = 1 != 2',
  'local n = 1; n += 1; vim.g.dialect = n',
  'local n = 4; n -= 1; vim.g.dialect = n',
  'vim.g.dialect = true ? 1 : 2',
  'vim.g.dialect = 3 & 1',
  'vim.g.dialect = 1 ~= 2',
  'vim.g.dialect = 0x10 + 1ULL == 17ULL',
}) do
  vim.g.dialect = 'unset'
  local ok, err = pcall(vim.cmd, 'lua ' .. src)
  local f, lerr = load(src)
  out[#out + 1] = table.concat({
    src,
    tostring(ok),
    ok and '' or (tostring(err):match('E%d+') or '?'),
    tostring(vim.g.dialect),
    f and 'load-ok' or tostring(lerr):gsub('^%[string ".-"%]:%d+: ', ''),
  }, ' | ')
end
local ok, err = pcall(vim.fn.luaeval, '1 != 2')
out[#out + 1] = 'luaeval | ' .. tostring(ok) .. ' | ' .. (ok and '' or tostring(err):match('E%d+') or '?')
io.stdout:write(vim.json.encode(out))
"""

EXPECTED = json.loads(r"""["version:LuaJIT 2.1.1774638290", "vim.g.dialect = 1 != 2 | false | E5107 | unset | unexpected symbol near '!'", "local n = 1; n += 1; vim.g.dialect = n | false | E5107 | unset | '=' expected near '+'", "local n = 4; n -= 1; vim.g.dialect = n | false | E5107 | unset | '=' expected near '-'", "vim.g.dialect = true ? 1 : 2 | false | E5107 | unset | unexpected symbol near '?'", "vim.g.dialect = 3 & 1 | false | E5107 | unset | unexpected symbol near '&'", "vim.g.dialect = 1 ~= 2 | true |  | true | load-ok", "vim.g.dialect = 0x10 + 1ULL == 17ULL | true |  | true | load-ok", "luaeval | false | E5107"]""")


def run(binary: str):
    with tempfile.TemporaryDirectory(prefix="luajit-dialect-") as tmp:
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
    print(f"[{'OK' if ok else 'FAIL'}] rvim LuaJIT dialect: {got}")
    if len(sys.argv) > 2 and Path(sys.argv[2]).exists():
        want = run(sys.argv[2])
        same = want == EXPECTED
        print(f"[{'OK' if same else 'FAIL'}] nvim oracle matches the expectation" + ("" if same else f": {want}"))
        ok = ok and same
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
