#!/usr/bin/env python3
"""#122/#124: rvim links every third-party dependency at the version Neovim 0.12.6 pins.

`make build` uses upstream's cmake.deps (deps.txt) like the release packages do, never Homebrew's
newer copies. Compares what the binary exposes with nvim 0.12.6:
- LuaJIT `jit.version` and its parser dialect (`!=` / `+=` rejected);
- libuv `vim.uv.version_string()` and its Unix socket path limit (`serverstart`);
- the tree-sitter ABI range and every bundled parser (ABI, symbol and field counts);
- `vim.lpeg.version`.
Usage: third_party_versions_parity.py RVIM [NVIM_ORACLE]
"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

CASE = r"""
local f, uv, ts = vim.fn, vim.uv, vim.treesitter
local out = {
  'luajit ' .. jit.version,
  'luajit dialect ' .. tostring(load('return 1 != 2') ~= nil) .. ' ' .. tostring(load('local n = 1; n += 1') ~= nil),
  'libuv ' .. uv.version_string(),
  'treesitter abi ' .. ts.minimum_language_version .. '..' .. ts.language_version,
  'lpeg ' .. tostring(type(vim.lpeg.version) == 'function' and vim.lpeg.version() or vim.lpeg.version),
}
for _, lang in ipairs({ 'c', 'lua', 'vim', 'vimdoc', 'query', 'markdown', 'markdown_inline' }) do
  local ok, info = pcall(ts.language.inspect, lang)
  if ok then
    local nsym = 0
    for _ in pairs(info.symbols) do nsym = nsym + 1 end
    out[#out + 1] = ('parser %s abi=%s symbols=%d fields=%d'):format(lang, info.abi_version, nsym, #info.fields)
  else
    out[#out + 1] = 'parser ' .. lang .. ' missing'
  end
end
-- Unix socket paths of an exact total length (sun_path is 104 bytes on Darwin, 108 on Linux)
local cwd = f.getcwd()
local function socket(total)
  local dir = cwd .. '/s'
  local name = '/' .. string.rep('x', total - #dir - 1)
  f.mkdir(dir, 'p')
  local path = dir .. name
  local ok, result = pcall(f.serverstart, path)
  if ok and result ~= '' then f.serverstop(result) end
  out[#out + 1] = ('serverstart %d %s %s'):format(#path, tostring(ok), ok and tostring(result == path) or tostring(result))
end
socket(100)
socket(120)
io.stdout:write(vim.json.encode(out))
"""

EXPECTED = json.loads(r"""["luajit LuaJIT 2.1.1774638290", "luajit dialect false false", "libuv 1.52.1", "treesitter abi 13..15", "lpeg LPeg 1.1.0", "parser c abi=15 symbols=275 fields=39", "parser lua abi=15 symbols=107 fields=23", "parser vim abi=15 symbols=569 fields=34", "parser vimdoc abi=15 symbols=50 fields=2", "parser query abi=15 symbols=35 fields=5", "parser markdown abi=15 symbols=86 fields=1", "parser markdown_inline abi=15 symbols=64 fields=0", "serverstart 100 true true", "serverstart 120 false Vim:Failed to start server: invalid argument"]""")


ROOT = Path(__file__).resolve().parents[1]


def run(binary: str, runtime: bool = False):
    env = editor_env(binary)
    if runtime and "VIMRUNTIME" not in env:
        env["VIMRUNTIME"] = str(ROOT / "runtime")
    base = "/private/tmp" if os.path.isdir("/private/tmp") else "/tmp"
    with tempfile.TemporaryDirectory(prefix="tpv-", dir=base) as tmp:
        Path(tmp, "case.lua").write_text(CASE)
        r = subprocess.run([binary, "--clean", "--headless", "-i", "NONE", "-n", "-l", "case.lua"], cwd=tmp,
                           capture_output=True, text=True, timeout=30, stdin=subprocess.DEVNULL, env=env)
        try:
            return json.loads(r.stdout)
        except ValueError:
            return f"<no json rc={r.returncode} out={r.stdout[:300]!r} err={r.stderr[:300]!r}>"


def main() -> int:
    rvim = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim")
    got = run(rvim, runtime=True)
    ok = got == EXPECTED
    if ok:
        print(f"[OK] rvim third-party versions equal nvim 0.12.6 ({len(EXPECTED)} rows)")
    else:
        diff = [(g, w) for g, w in zip(got, EXPECTED) if g != w] if isinstance(got, list) else got
        print(f"[FAIL] rvim third-party versions differ from 0.12.6: {diff}")
    if len(sys.argv) > 2 and Path(sys.argv[2]).exists():
        want = run(sys.argv[2])
        same = want == EXPECTED
        print(f"[{'OK' if same else 'FAIL'}] nvim oracle matches the expectation" + ("" if same else f": {want}"))
        ok = ok and same
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
