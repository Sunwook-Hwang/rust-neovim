#!/usr/bin/env python3
"""rvi matches C Neovim v0.12.5 on the .28 message/codec parity repros.

Runs the same headless Lua on build/reovim (rvi) and build/baseline (C) and compares:
vim.json error position prefix, vim.iconv on control bytes, regex error texts with a
literal '%', Lua error values that are not strings ("[NULL]"), and the process exit for a
Lua error whose __tostring raises. vim.mpack.encode outside the 64-bit integer range is a
documented divergence and is pinned to rvi's lossless float encoding.
"""
from pathlib import Path
import os
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
RVI = ROOT / "build/reovim/bin/nvim"
C = ROOT / "build/baseline/bin/nvim"
RUNTIME = ROOT / "runtime"

PROBE = r"""
local out = {}
local function add(name, ...) out[#out + 1] = name .. '=' .. table.concat(vim.tbl_map(tostring, { ... }), '|') end
local function err(f, ...) local ok, e = pcall(f, ...); return ok and 'OK' or tostring(e) end

-- vim.json: luaL_error position prefix (non-tail call so level 1 is this chunk).
add('json_decode', err(function() local r = vim.json.decode('[1,]'); return r end))
add('json_encode', err(function() local r = vim.json.encode({ f = print }); return r end))
add('json_nesting', err(function() local r = vim.json.decode(('['):rep(2000)); return r end))

-- vim.iconv: one '?' per unconvertible control byte, like vim.fn.iconv.
for _, b in ipairs({ 1, 9, 31, 127 }) do
  add('iconv_' .. b, #vim.iconv(string.char(b), 'utf-16', 'cp1252'), #vim.fn.iconv(string.char(b), 'utf-16', 'cp1252'))
end

-- Regex messages keep the literal '%'.
add('E1273', err(vim.fn.match, 'a', [[\%#=2\%l]]))
add('E1204_bt', err(vim.fn.match, 'a', [[\%#=1\%.3l]]))
add('E1204_nfa', err(vim.fn.match, 'a', [[\%#=2\%.3l]]))
add('E1281', err(vim.fn.matchstr, 'a', [[a\%#=1]]))

-- Non-string Lua error values print "[NULL]".
add('err_none', err(vim.cmd, 'lua error()'))
add('err_table', err(vim.cmd, 'lua error({})'))
add('err_luaeval', err(vim.fn.luaeval, 'error()'))
add('err_string', err(vim.cmd, 'lua error("plain")'))
io.stdout:write(table.concat(out, '\n'), '\n')
"""

MPACK = r"""
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
io.stdout:write(hex(vim.mpack.encode(2 ^ 64)), ' ', hex(vim.mpack.encode(-1e19)), ' ',
  hex(vim.mpack.encode(2 ^ 63)), ' ', hex(vim.mpack.encode(-2 ^ 63)), ' ',
  tostring(vim.mpack.decode(vim.mpack.encode(2 ^ 64)) == 2 ^ 64), '\n')
"""

PANIC = 'lua error(setmetatable({}, {__tostring = function() error("ts") end}))'


def run(binary, args, cwd):
    env = {**os.environ, "VIMRUNTIME": str(RUNTIME)}
    for name in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME"):
        env[name] = str(Path(cwd) / "xdg")
    return subprocess.run([str(binary), "--clean", "--headless", *args], cwd=cwd, env=env,
                          text=True, capture_output=True, timeout=60)


def main():
    for binary in (RVI, C):
        if not binary.is_file():
            raise SystemExit(f"Missing {binary}; run make build and make baseline")
    with tempfile.TemporaryDirectory() as tmp:
        probe = Path(tmp) / "probe.lua"
        probe.write_text(PROBE)
        results = {b: run(b, ["-l", "probe.lua"], tmp) for b in (RVI, C)}
        for b, r in results.items():
            assert r.returncode == 0, (b, r.returncode, r.stderr)
        rvi_lines, c_lines = (results[b].stdout.splitlines() for b in (RVI, C))
        diffs = [(a, b) for a, b in zip(rvi_lines, c_lines) if a != b]
        assert len(rvi_lines) == len(c_lines) and not diffs, "rvi vs C:\n" + "\n".join(
            f"  rvi: {a}\n  C:   {b}" for a, b in diffs)
        joined = results[RVI].stdout
        assert "json_decode=probe.lua:" in joined, joined
        assert "iconv_1=1|1" in joined, joined
        assert "missing value in '\\%l'" in joined and "Atom '\\%#=1'" in joined, joined
        assert "Lua: [NULL]" in joined, joined

        mpack = Path(tmp) / "mpack.lua"
        mpack.write_text(MPACK)
        got = run(RVI, ["-l", "mpack.lua"], tmp)
        assert got.returncode == 0, got.stderr
        # 2^64 and -1e19 do not fit uint64/int64: rvi keeps the value as a float;
        # C emits wrapped integers from an out-of-range double-to-integer cast.
        assert got.stdout.split() == [
            "ca5f800000", "cbc3e158e460913d00", "cf8000000000000000", "d38000000000000000", "true",
        ], got.stdout

        panics = {b: run(b, ["-c", PANIC, "-c", "qa!"], tmp) for b in (RVI, C)}
        for b, r in panics.items():
            assert r.returncode == 1, (b, r.returncode, r.stderr)
            assert "PANIC: unprotected error in call to Lua API" in r.stderr and "ts" in r.stderr, (b, r.stderr)
    print(f"parity .28 messages: {len(rvi_lines)} probes equal to C, mpack range pinned, panic exit equal")
    return 0


if __name__ == "__main__":
    sys.exit(main())
