#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.uv os/cpu info, fs_* (open, write, read, fstat, mkdir, copyfile, rename, symlink,
readlink, realpath, scandir, unlink, rmdir), new_* handles, and vim.glob match vs to_lpeg,
rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
local api = vim.api
local work = vim.fn.getcwd()

local cases = {
  {
    name = "uv.os_info_and_cpu",
    lua = function()
      local u = vim.uv.os_uname()
      local cpus = vim.uv.cpu_info()
      return {
        vim.uv.os_homedir(),
        vim.uv.os_tmpdir(),
        u.sysname,
        #cpus > 0,
      }
    end,
  },
  {
    name = "uv.fs_open_write_read_fstat_close",
    lua = function()
      local p = work .. "/lua_rw.txt"
      local fd = assert(vim.uv.fs_open(p, "w", 420))
      local wn = assert(vim.uv.fs_write(fd, "hello-uv", 0))
      assert(vim.uv.fs_close(fd))
      local rfd = assert(vim.uv.fs_open(p, "r", 420))
      local st = assert(vim.uv.fs_fstat(rfd))
      local data = assert(vim.uv.fs_read(rfd, st.size, 0))
      assert(vim.uv.fs_close(rfd))
      local acc = vim.uv.fs_access(p, "R")
      return { wn, st.size, data, acc }
    end,
  },
  {
    name = "uv.fs_mkdir_copy_rename_symlink_readlink_realpath_scandir_unlink_rmdir",
    lua = function()
      local d = work .. "/lua_dir"
      assert(vim.uv.fs_mkdir(d, 493))
      local f1 = d .. "/a.txt"
      local f2 = d .. "/b.txt"
      local f3 = d .. "/c.txt"
      local lnk = d .. "/link.txt"
      local fd = assert(vim.uv.fs_open(f1, "w", 420))
      assert(vim.uv.fs_write(fd, "abc", 0))
      assert(vim.uv.fs_close(fd))
      assert(vim.uv.fs_copyfile(f1, f2))
      assert(vim.uv.fs_rename(f2, f3))
      assert(vim.uv.fs_symlink(f1, lnk))
      local target = assert(vim.uv.fs_readlink(lnk))
      local rp = assert(vim.uv.fs_realpath(lnk))
      local sc = assert(vim.uv.fs_scandir(d))
      local names = {}
      while true do
        local name = vim.uv.fs_scandir_next(sc)
        if not name then break end
        names[#names + 1] = name
      end
      table.sort(names)
      assert(vim.uv.fs_unlink(lnk))
      assert(vim.uv.fs_unlink(f3))
      assert(vim.uv.fs_unlink(f1))
      assert(vim.uv.fs_rmdir(d))
      return { target:match("a%.txt$") ~= nil, rp:match("a%.txt$") ~= nil, names }
    end,
  },
  {
    name = "uv.new_handles",
    lua = function()
      local t = vim.uv.new_timer()
      local p = vim.uv.new_pipe(false)
      local tcp = vim.uv.new_tcp()
      local fse = vim.uv.new_fs_event()
      local ok = t ~= nil and p ~= nil and tcp ~= nil and fse ~= nil
      t:close(); p:close(); tcp:close(); fse:close()
      return { ok }
    end,
  },
  {
    name = "glob.match_vs_to_lpeg",
    lua = function()
      local g1 = vim.glob.to_lpeg("*.lua")
      local g2 = vim.glob.to_lpeg("src/**/*.rs")
      local g3 = vim.glob.to_lpeg("foo_?.txt")
      return {
        g1:match("init.lua") ~= nil,
        g1:match("init.scm") ~= nil,
        g2:match("src/a/b/main.rs") ~= nil,
        g2:match("lib/main.rs") ~= nil,
        g3:match("foo_1.txt") ~= nil,
        g3:match("foo_12.txt") ~= nil,
      }
    end,
  },
}
-- Each editor runs in its own temp cwd: report paths under it as <WORK>.
local work = vim.fn.getcwd()
local function norm(v)
  if type(v) == "string" then return (v:gsub(vim.pesc(work), "<WORK>")) end
  if type(v) == "table" then
    local t = {}
    for k, x in pairs(v) do t[k] = norm(x) end
    return t
  end
  return v
end
local out = {}
for _, c in ipairs(cases) do
  local ok, res = pcall(c.lua)
  out[c.name] = ok and norm(res) or { error = tostring(res) }
end
vim.fn.writefile({ vim.json.encode(out) }, vim.env.PARITY_RESULT)
"""


def check(got: dict) -> list[str]:
    return [f"{k}: rvim error {v['error']}" for k, v in got.items() if isinstance(v, dict) and "error" in v]


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE, check=check))
