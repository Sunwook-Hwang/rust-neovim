#!/usr/bin/env python3
"""The builtin `vim.*` Lua embedded by crates/core/build.rs is the repo's runtime/.

Reads the newest build-script output (`lua_modules.rs` + `lua_module_*.bin`)
under target/, loads each blob and the matching `runtime/lua/vim/` source in
LuaJIT, and requires the same bytecode up to constant-table order (see CANON). A declared local
modification in runtime/ (third_party/neovim/UPSTREAM.toml) is therefore what
ships, and the file on disk and the embedded copy cannot drift apart.
"""
from __future__ import annotations

import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
RUNTIME_LUA = ROOT / "runtime/lua"


def newest_lua_modules_rs() -> Path:
    explicit = os.environ.get("RVI_LUA_MODULES_RS")
    if explicit:
        return Path(explicit)
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
    found = list(target.glob("*/build/reovim-lua*/**/out/lua_modules.rs")) or list(
        target.glob("*/build/reovim-core*/**/out/lua_modules.rs")
    )
    if not found:
        raise SystemExit(f"embedded_lua_runtime_identity_verify: no lua_modules.rs under {target} (build first)")
    return max(found, key=lambda p: p.stat().st_mtime)


def embedded_modules(lua_modules_rs: Path) -> list[tuple[str, Path]]:
    text = lua_modules_rs.read_text()
    blobs = dict(re.findall(r'static (MODULE_\d+): \[u8; \d+\] = \*include_bytes!\("([^"]+)"\);', text))
    rows = re.findall(r'Module \{ name: c"([^"]+)", data: &(MODULE_\d+) \}', text)
    if len(rows) != len(blobs):
        raise SystemExit(f"embedded_lua_runtime_identity_verify: {len(rows)} modules for {len(blobs)} blobs in {lua_modules_rs}")
    if not rows:
        raise SystemExit(f"embedded_lua_runtime_identity_verify: no modules parsed from {lua_modules_rs}")
    return [(name, Path(blobs[sym])) for name, sym in rows]


def disk_path(name: str) -> Path:
    return RUNTIME_LUA / (name.replace(".", "/") + ".lua")


def luajit() -> str:
    for candidate in (os.environ.get("REOVIM_LUAJIT"),
                      *(os.path.join(os.environ[v], "bin/luajit") for v in ("PREFIX_PATH", "DEPS_PREFIX", "HOMEBREW_PREFIX")
                        if os.environ.get(v)),
                      shutil.which("luajit")):
        if candidate and os.path.isfile(candidate):
            return candidate
    raise SystemExit("embedded_lua_runtime_identity_verify: luajit not found")


# LuaJIT bytecode is not byte-reproducible: template-table constants come out in
# hash order, and the string hash is seeded per process. Compare a canonical form
# instead: instructions, number constants, GC constants (tables sorted, child
# prototypes recursed) and upvalue names. Debug line info is left out.
CANON = r"""
local ju = require('jit.util')
local function ser(v, seen)
  local t = type(v)
  if t == 'table' then
    seen = seen or {}
    if seen[v] then return '<cycle>' end
    seen[v] = true
    local keys = {}
    for k, x in pairs(v) do keys[#keys + 1] = ser(k, seen) .. '=' .. ser(x, seen) end
    seen[v] = nil
    table.sort(keys)
    return '{' .. table.concat(keys, ',') .. '}'
  elseif t == 'string' then return ('%q'):format(v)
  else return tostring(v) end
end
local function canon(fn, out)
  local info = ju.funcinfo(fn)
  out[#out + 1] = ('P %s %s %s %s %s'):format(info.params, info.bytecodes, info.gcconsts, info.nconsts, tostring(info.isvararg))
  for pc = 1, info.bytecodes - 1 do
    local ins, m = ju.funcbc(fn, pc)
    out[#out + 1] = ('I %d %d'):format(ins, m)
  end
  for i = 0, info.nconsts - 1 do out[#out + 1] = 'N ' .. tostring(ju.funck(fn, i)) end
  for i = 1, info.gcconsts do
    local k = ju.funck(fn, -i)
    if type(k) == 'proto' or type(k) == 'function' then canon(k, out) else out[#out + 1] = 'K ' .. ser(k) end
  end
  for i = 0, info.upvalues - 1 do out[#out + 1] = 'U ' .. tostring(ju.funcuvname(fn, i)) end
end
local failed = 0
local i = 1
while i <= #arg do
  local name, blob_path, src_path = arg[i], arg[i + 1], arg[i + 2]
  local blob = assert(io.open(blob_path, 'rb')):read('*a')
  local src = assert(io.open(src_path, 'rb')):read('*a')
  local a, b = {}, {}
  canon(assert(loadstring(blob:sub(1, -2), name)), a)
  canon(assert(loadstring(src, name)), b)
  if table.concat(a, '\n') ~= table.concat(b, '\n') then
    print('DIFF ' .. name)
    failed = failed + 1
  end
  i = i + 3
end
os.exit(failed == 0 and 0 or 1)
"""


def main() -> int:
    lua_modules_rs = newest_lua_modules_rs()
    embedded = embedded_modules(lua_modules_rs)
    missing = [name for name, _ in embedded if not disk_path(name).is_file()]
    if missing:
        print("embedded_lua_runtime_identity_verify: FAIL", *(f"{n}: no file in runtime/lua" for n in missing), sep="\n  ")
        return 1
    args = [a for name, blob in embedded for a in (name, str(blob), str(disk_path(name)))]
    proc = subprocess.run([luajit(), "-", *args], input=CANON, text=True, capture_output=True)
    if proc.returncode != 0:
        print("embedded_lua_runtime_identity_verify: FAIL (embedded copy differs from runtime/lua)")
        print(proc.stdout + proc.stderr)
        return 1
    print(f"embedded_lua_runtime_identity_verify: ok ({len(embedded)} modules from {lua_modules_rs.parent.name})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
