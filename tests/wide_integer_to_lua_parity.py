#!/usr/bin/env python3
"""64-bit integers reach Lua scripts as in nvim 0.12.6, and `vim.rvim.explorer` names files as a script does.

FLOW   a file explorer in Lua lists a directory with `vim.rvim.explorer.scan_dir()` and compares the `key` of an
       entry with the one it makes from `uv.fs_lstat()` before it renames, deletes or copies the file. Runs in a
       temporary directory (rvim only), and the comparison alone in system directories: on macOS their files have
       inode numbers above 2^53. On macOS a library in front of lstat() also gives files the numbers of NUMBERS.
FILES  what the stat functions of both editors say about files with large sizes and unusual times, and that
       scan_dir() has the numbers that `uv.fs_lstat()` has.
VALUES numbers around 2^31, 2^32, 1e14, 2^53 and 2^63 through the API, variables, vim.fn, JSON, msgpack, timers,
       extmarks and diagnostics: type, tostring(), string.format('%d') and concatenation.

Usage: wide_integer_to_lua_parity.py [rvi-binary]
"""

from __future__ import annotations

import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
SYSTEM_DIRS = ["/usr/bin", "/usr/lib", "/System/Volumes", "/dev", "/"]
SIZES = [0, 2**31 - 1, 2**31, 2**32 + 1, 10**14 + 1, 2**53 - 1, 2**53 + 1]
NUMBERS = [0, 7, 2**31 - 1, 2**31, 2**32 - 1, 2**32, 10**14 - 1, 10**14, 123456789012345, 2**53 - 1, 2**53, 2**53 + 1,
           1152921500312612124, 2**63 - 1, 2**63, 2**64 - 2]
TIMES = [0, 1, 2**31 - 1, 2**31, 2**32 + 1, -1]

FAKE_LSTAT = r"""
#include <sys/stat.h>
unsigned long long fake_inode = 0;
int fake_device = 0;
static int fake_lstat(const char *path, struct stat *st) {
  int result = lstat(path, st);
  if (result == 0 && fake_inode != 0) { st->st_ino = fake_inode - 1; st->st_dev = fake_device; }
  return result;
}
__attribute__((used, section("__DATA,__interpose"))) static struct { const void *new, *old; } interpose[] = {
  { (const void *)fake_lstat, (const void *)lstat } };
"""

COMMON = r"""
local out = assert(io.open(vim.env.PARITY_OUT, 'w'))
local function say(...) out:write(table.concat({ ... }, ' '), '\n') end
local function show(value)
  if type(value) ~= 'number' then return type(value) .. ' ' .. vim.inspect(value):gsub('%s+', ' ') end
  local ok, digits = pcall(string.format, '%d', value)
  return ('number %s %s %s %.17g'):format(tostring(value), ok and digits or 'no %d', '' .. value, value)
end
local function script_key(path)
  local stat = vim.uv.fs_lstat(path)
  return stat and table.concat({ stat.type, stat.dev, stat.ino }, ':')
end
"""

FLOW = COMMON + r"""
local scan = vim.rvim.explorer.scan_dir
local root = vim.env.PARITY_DIR
local function entry(name)
  for _, e in ipairs(scan(root, { hidden = true, sort = 'name', reverse = false })) do
    if e.name == name then return e end
  end
end
local function checked(name)
  local e = assert(entry(name), name .. ' is not listed')
  assert(e.key == script_key(e.path), 'File changed externally; refresh before editing: ' .. e.path)
  return e
end
local function step(what, f)
  local ok, err = pcall(f)
  say(what, ok and 'done' or tostring(err))
end
step('rename', function()
  local e = checked('a')
  assert(vim.uv.fs_rename(e.path, root .. '/renamed'))
  assert(not entry('a') and checked('renamed').key == e.key)
end)
step('copy', function()
  local e = checked('b')
  assert(vim.uv.fs_copyfile(e.path, root .. '/copy'))
  assert(checked('copy').key ~= checked('b').key)
end)
step('delete', function()
  assert(vim.uv.fs_unlink(checked('c').path))
  assert(not entry('c'))
end)
step('replace', function()
  local e = checked('b')
  assert(vim.uv.fs_rename(root .. '/copy', e.path))
  assert(e.key ~= script_key(e.path), 'another file under the same name has the same key')
end)
for _, dir in ipairs(vim.split(vim.env.PARITY_SYSTEM, ':')) do
  local listed, bad = scan(dir, { hidden = true, sort = 'name', reverse = false }), {}
  for _, e in ipairs(listed) do
    local now = script_key(e.path)
    if now and now ~= e.key then bad[#bad + 1] = e.path .. ': listed ' .. e.key .. ', now ' .. now end
  end
  say('system', dir, #bad == 0 and 'done' or #bad .. ' of ' .. #listed .. ' differ, ' .. bad[1])
end
if vim.env.DYLD_INSERT_LIBRARIES then
  local ffi = require('ffi')
  ffi.cdef('unsigned long long fake_inode; int fake_device;')
  for number in vim.gsplit(vim.env.PARITY_NUMBERS, ' ') do
    -- One more than the number: 0 is "leave the stat as it is".
    ffi.C.fake_inode = assert(loadstring('return ' .. number .. 'ULL + 1'))()
    ffi.C.fake_device = number % 3 - 1
    local e = entry('b')
    local stat = vim.uv.fs_lstat(e.path)
    say('inode', number, e.key == script_key(e.path) and (number == '7') == (stat.ino == 7) and 'done'
      or e.key .. ' is not ' .. script_key(e.path))
  end
end
out:close()
vim.cmd('qa!')
"""

FILES = COMMON + r"""
local root = vim.env.PARITY_FILES
local native = vim.rvim and vim.rvim.explorer.scan_dir(root, { hidden = true, sort = 'name', reverse = false })
local seen = {}
for _, e in ipairs(native or {}) do seen[e.name] = e end
for _, name in ipairs(vim.fn.readdir(root)) do
  local path = root .. '/' .. name
  local stat = vim.uv.fs_lstat(path)
  say(name, 'uv', show(stat.size), '|', show(stat.mtime.sec), '|', show(stat.mtime.nsec), '|', show(stat.mode))
  say(name, 'fn', show(vim.fn.getfsize(path)), '|', show(vim.fn.getftime(path)))
  say(name, 'eval', show(vim.api.nvim_eval(('getfsize(%q)'):format(path))))
  say(name, 'equal', tostring(stat.size == vim.fn.getfsize(path)), tostring(stat.mtime.sec == vim.fn.getftime(path)))
  local e = seen[name]
  if native and not (e and e.size == stat.size and e.mtime == stat.mtime.sec and e.key == script_key(path)) then
    say(name, 'scan_dir() differs from uv.fs_lstat():', e and show(e.size) .. ' ' .. show(e.mtime) .. ' ' .. e.key or 'none')
  end
end
out:close()
vim.cmd('qa!')
"""

VALUES = COMMON + r"""
local numbers = {}
for _, near in ipairs({ '0', '2147483648', '4294967296', '99999999999999', '100000000000000', '123456789012345',
  '9007199254740992', '1152921500312612124', '9223372036854775807' }) do
  for _, d in ipairs({ '-2', '-1', '+0', '+1', '+2' }) do
    for _, sign in ipairs({ '', '-' }) do
      numbers[#numbers + 1] = vim.fn.execute(('echo %s%s%s'):format(sign, near, d)):gsub('%s', '')
    end
  end
end
local ns, timer = vim.api.nvim_create_namespace('wide'), vim.uv.new_timer()
local ways = {
  eval = function(n) return vim.api.nvim_eval(n) end,
  list = function(n) return vim.api.nvim_eval(('[%s, {"a": %s}]'):format(n, n)) end,
  fn = function(n) return vim.fn.str2nr(n) end,
  fn_arg = function(n) return vim.fn.string(vim.api.nvim_eval(n)) end,
  luaeval = function(n) return vim.fn.execute(('echo luaeval("_A", %s) type(luaeval("_A", %s))'):format(n, n)) end,
  lua_string = function(n) return vim.fn.eval(('luaeval("tostring(_A) .. string.format([[%%d]], _A)", %s)'):format(n)) end,
  var = function(n) vim.cmd('let g:wide = ' .. n) return vim.g.wide end,
  var_back = function(n) vim.g.wide = tonumber(n) return vim.fn.execute('echo g:wide type(g:wide)') end,
  api_var = function(n) vim.api.nvim_buf_set_var(0, 'wide', tonumber(n)) return vim.b.wide end,
  json = function(n) return vim.json.decode(n) end,
  json_back = function(n) return vim.json.encode({ tonumber(n) }) end,
  fn_json = function(n) return vim.fn.json_decode(n) end,
  fn_json_back = function(n) return vim.fn.json_encode(tonumber(n)) end,
  mpack = function(n) return vim.mpack.decode(vim.mpack.encode(tonumber(n))) end,
  msgpack = function(n) return vim.fn.msgpackparse(vim.fn.msgpackdump({ vim.api.nvim_eval(n) }))[1] end,
  exec = function(n) return vim.api.nvim_exec2('echo ' .. n, { output = true }).output end,
  timer = function(n) timer:set_repeat(tonumber(n)) return timer:get_repeat() end,
  extmark = function(n) return vim.api.nvim_buf_set_extmark(0, ns, 0, 0, { id = tonumber(n) }) end,
  extmarks = function() return vim.api.nvim_buf_get_extmarks(0, ns, 0, -1, {}) end,
  buffer = function(n) return vim.api.nvim_buf_is_valid(tonumber(n)) end,
  line_count = function(n) return vim.api.nvim_buf_get_lines(0, 0, tonumber(n), false) end,
  option = function(n) vim.o.undolevels = tonumber(n) return vim.o.undolevels end,
  inspect = function(n) return vim.inspect(tonumber(n)) end,
  diagnostic = function(n)
    vim.diagnostic.set(ns, 0, { { lnum = 0, col = 0, message = 'm', code = tonumber(n), user_data = { tonumber(n) } } })
    local got = vim.diagnostic.get(0)[1]
    return show(got.code) .. ' ' .. show(got.user_data[1])
  end,
}
local names = vim.tbl_keys(ways)
table.sort(names)
for _, name in ipairs(names) do
  vim.api.nvim_buf_clear_namespace(0, ns, 0, -1)
  for _, n in ipairs(numbers) do
    local ok, value = pcall(ways[name], n)
    say(name, n, ok and show(value) or 'error ' .. tostring(value):gsub('%s+', ' '))
  end
end
local function kinds(tag, t)
  for _, key in ipairs({ 'dev', 'ino', 'size', 'blocks', 'gen', 'type', 'bsize', 'bavail', 'files', 'ffree', 'maxrss' }) do
    if t[key] ~= nil then say(tag, key, type(t[key])) end
  end
end
kinds('fs_stat', vim.uv.fs_stat('/'))
kinds('fs_statfs', vim.uv.fs_statfs('/'))
kinds('getrusage', vim.uv.getrusage())
say('hrtime', type(vim.uv.hrtime()), type(vim.uv.now()), type(vim.uv.get_total_memory()), type(vim.uv.os_getpid()))
say('pid', tostring(vim.fn.getpid() == vim.uv.os_getpid()), show(vim.fn.getpid()):gsub('%d+', 'N'))
say('changedtick', type(vim.b.changedtick), tostring(vim.b.changedtick == vim.api.nvim_buf_get_changedtick(0)))
say('root', show(vim.uv.fs_stat('/').dev), show(vim.uv.fs_stat('/').ino))
for _, path in ipairs({ '/usr/bin/env', '/usr/bin', '/System/Volumes/Data' }) do
  local stat = vim.uv.fs_lstat(path)
  if stat then say(path, show(stat.dev), show(stat.ino), script_key(path)) end
end
out:close()
vim.cmd('qa!')
"""


def run(binary: Path, tmp: Path, name: str, script: str, **more: str) -> list[str]:
    home = Path(tempfile.mkdtemp(prefix=f"{name}-", dir=tmp))
    probe, out = home / "probe.lua", home / "out"
    probe.write_text(script, encoding="utf-8")
    ended = subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe), "-c", "qa!"],
        env=editor_env(binary, home, PARITY_OUT=str(out), **more), cwd=home, timeout=300, check=False,
        stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True, errors="replace",
    )
    text = out.read_text(encoding="utf-8", errors="replace") if out.exists() else ""
    text += f"ended {ended.returncode} {ended.stderr[-300:]!r}"
    return re.sub(r"(\.\.\.)?[\w./+-]*/probe\.lua", "PROBE", text).splitlines()


def make_files(root: Path) -> None:
    root.mkdir()
    for size in SIZES:
        with (root / f"size-{size}").open("wb") as file:
            try:
                file.truncate(size)
            except OSError:
                pass  # this file system has a lower limit
    for time in TIMES:
        (root / f"time-{time}").touch()
        try:
            os.utime(root / f"time-{time}", ns=(time * 10**9 + 123_456_789,) * 2)
        except (OSError, OverflowError):
            pass


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    if not rvi.is_file():
        print(f"wide_integer_to_lua_parity: missing binary {rvi}")
        return 1
    oracle = pinned_nvim()
    with tempfile.TemporaryDirectory() as name:
        tmp = Path(name).resolve()
        flow, files = tmp / "flow", tmp / "files"
        flow.mkdir()
        for leaf in "abc":
            (flow / leaf).write_text(leaf, encoding="utf-8")
        make_files(files)
        system = ":".join(d for d in SYSTEM_DIRS if os.path.isdir(d))
        more, expected = {}, 5 + system.count(":") + 1
        if sys.platform == "darwin" and shutil.which("cc"):
            library = tmp / "lstat.dylib"
            subprocess.run(["cc", "-dynamiclib", "-o", str(library), "-x", "c", "-"], input=FAKE_LSTAT, text=True, check=True)
            more = {"DYLD_INSERT_LIBRARIES": str(library), "PARITY_NUMBERS": " ".join(map(str, NUMBERS))}
            expected += len(NUMBERS)
        steps = run(rvi, tmp, "flow", FLOW, PARITY_DIR=str(flow), PARITY_SYSTEM=system, **more)
        want, got = (
            run(binary, tmp, "files", FILES, PARITY_FILES=str(files)) + run(binary, tmp, "values", VALUES)
            for binary in (oracle, rvi)
        )
    failed = [line for line in steps[:-1] if not line.endswith(" done")]
    if len(steps) != expected or steps[-1] != "ended 0 ''":
        failed.append(f"{len(steps)} of {expected} steps, {steps[-1]}")
    for line in failed:
        print(f"  explorer: {line}")
    bad = [(w, g) for w, g in zip(want, got) if w != g]
    for w, g in bad[:15]:
        print(f"  nvim: {w}\n  rvim: {g}")
    same = len(want) == len(got) and len(want) > 1000
    print(f"wide_integer_to_lua_parity: {len(want) - len(bad)}/{len(want)} lines match (rvim has {len(got)}), "
          f"{len(failed)} explorer steps fail")
    return int(bool(failed or bad) or not same)


if __name__ == "__main__":
    sys.exit(main())
