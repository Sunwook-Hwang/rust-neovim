#!/usr/bin/env python3
"""Marktree operation matrix against pinned nvim 0.12.6.

Every step compares the whole tree (`nvim__buf_debug_extmarks`: node shape, keys and the
per-node intersection sets), the public extmark queries and the overlap queries. A long
range that descends into an internal node starts "before the first key" there (index -1),
which is where the child slot arithmetic used to overflow.
"""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

SCRIPT = r"""
local api = vim.api
local out_path = _G.arg[1]
local ns = api.nvim_create_namespace('marktree_matrix')
local result = {}

local seed = 1
local function rnd(n) -- 0 .. n-1
  seed = (seed * 48271) % 2147483647
  return seed % n
end

local buf
local function fresh(lines)
  buf = api.nvim_create_buf(true, false)
  api.nvim_set_current_buf(buf)
  vim.bo[buf].undolevels = -1
  local text = {}
  for i = 1, lines do text[i] = ('%04d abcdefghijklmnop'):format(i) end
  api.nvim_buf_set_lines(buf, 0, -1, false, text)
  vim.bo[buf].undolevels = 1000
end

local function snap(name)
  local tree = api.nvim__buf_debug_extmarks(buf, true, false)
  local marks = api.nvim_buf_get_extmarks(buf, ns, 0, -1, { details = true })
  local overlap = {}
  local n = api.nvim_buf_line_count(buf)
  for _, row in ipairs({ 0, math.floor(n / 3), math.floor(n / 2), n - 1 }) do
    local ids = {}
    for _, m in ipairs(api.nvim_buf_get_extmarks(buf, ns, { row, 3 }, { row, 6 }, { overlap = true })) do
      ids[#ids + 1] = m[1]
    end
    overlap[#overlap + 1] = table.concat(ids, ',')
  end
  local kinds = {}
  for _, kind in ipairs({ 'virt_text', 'virt_lines', 'sign', 'highlight' }) do
    kinds[#kinds + 1] = #api.nvim_buf_get_extmarks(buf, ns, 0, -1, { type = kind })
  end
  result[#result + 1] = {
    name = name,
    marks = #marks,
    tree = vim.fn.sha256(tree),
    details = vim.fn.sha256(vim.inspect(marks)),
    overlap = overlap,
    kinds = kinds,
  }
end

local function pair(id, r1, c1, r2, c2, extra)
  local opts = { id = id, end_row = r2, end_col = c2, strict = false }
  for k, v in pairs(extra or {}) do opts[k] = v end
  return api.nvim_buf_set_extmark(buf, ns, r1, c1, opts)
end

-- 1. Ranges between head / middle / tail slots of trees around each node-split size.
for _, n in ipairs({ 1, 9, 10, 18, 19, 20, 29, 38, 39, 60, 199, 200, 400, 800 }) do
  fresh(n)
  for i = 0, n - 1 do api.nvim_buf_set_extmark(buf, ns, i, 2, { id = i + 1 }) end
  snap('build ' .. n)
  local id = 10000
  local slots = {}
  for _, s in ipairs({ 0, 1, 8, 9, 10, 18, 19, 20, math.floor(n / 2), n - 20, n - 10, n - 2, n - 1 }) do
    if s >= 0 and s < n and not vim.tbl_contains(slots, s) then slots[#slots + 1] = s end
  end
  for _, a in ipairs(slots) do
    for _, b in ipairs(slots) do
      if a <= b then
        id = id + 1
        pair(id, a, 1, b, 5)
      end
    end
  end
  snap('pairs ' .. n)
  -- join and rebalance: delete at head, tail and middle in turn
  for i = 0, math.floor(n / 3) do
    api.nvim_buf_del_extmark(buf, ns, i + 1)
    api.nvim_buf_del_extmark(buf, ns, n - i)
    api.nvim_buf_del_extmark(buf, ns, math.floor(n / 2) + (i % 2 == 0 and i or -i))
    if i % 20 == 0 then snap('delete ' .. n .. ' ' .. i) end
  end
  snap('deleted ' .. n)
  for i = 10001, id, 2 do api.nvim_buf_del_extmark(buf, ns, i) end
  snap('half pairs ' .. n)
  for i = 10002, id, 2 do api.nvim_buf_del_extmark(buf, ns, i) end
  snap('no pairs ' .. n)
end

-- 2. Text edits at head / middle / tail with undo and redo restoring the ranges.
for _, n in ipairs({ 19, 20, 200, 500 }) do
  for _, where in ipairs({ 'head', 'middle', 'tail' }) do
    local row = ({ head = 0, middle = math.floor(n / 2), tail = n - 6 })[where]
    fresh(n)
    for i = 0, n - 1 do
      pair(i + 1, i, 2, math.min(n - 1, i + i % 37), 6, { right_gravity = i % 2 == 0, end_right_gravity = i % 3 == 0 })
    end
    local tag = where .. ' ' .. n .. ' '
    local edits = {
      delete = function() api.nvim_buf_set_lines(buf, row, row + 5, false, {}) end,
      insert = function() api.nvim_buf_set_lines(buf, row, row, false, { 'inserted 1', 'inserted 2', 'inserted 3' }) end,
      split = function() api.nvim_buf_set_text(buf, row, 4, row, 4, { '', '' }) end,
      join = function() vim.cmd(('%d,%djoin'):format(row + 1, row + 4)) end,
      replace = function() api.nvim_buf_set_text(buf, row, 1, row + 3, 5, { 'QQ' }) end,
      substitute = function() vim.cmd(('silent %d,%ds/bcd/\\r/'):format(row + 1, row + 3)) end,
      move = function() vim.cmd(('silent %d,%dmove %s'):format(row + 1, row + 3, where == 'head' and '$' or '0')) end,
    }
    for _, name in ipairs({ 'delete', 'insert', 'split', 'join', 'replace', 'substitute', 'move' }) do
      edits[name]()
      vim.cmd('let &undolevels = &undolevels')
      snap(tag .. name)
      vim.cmd('silent undo')
      snap(tag .. name .. ' undo')
      vim.cmd('silent redo')
      snap(tag .. name .. ' redo')
      vim.cmd('silent undo')
    end
  end
end

-- 3. Random mix of every operation on one tree per seed.
local decor = {
  {},
  { virt_text = { { 'v' } }, virt_text_pos = 'inline' },
  { virt_lines = { { { 'l' } } } },
  { sign_text = 'S' },
  { hl_group = 'Error' },
  { invalidate = true, hl_group = 'Error' },
  { undo_restore = false },
}
for s = 1, 12 do
  seed = s * 7919
  fresh(150)
  local ids = 40 + s * 60
  for step = 1, 1200 do
    local n = api.nvim_buf_line_count(buf)
    local op = rnd(20)
    if op < 9 then
      local r1 = rnd(n)
      local r2 = rnd(4) == 0 and rnd(n) or math.min(n - 1, r1 + rnd(6))
      if r2 < r1 then r1, r2 = r2, r1 end
      local extra = vim.tbl_extend('force', {
        right_gravity = rnd(2) == 0,
        end_right_gravity = rnd(2) == 0,
      }, decor[rnd(#decor) + 1])
      local c1, c2 = rnd(20), rnd(20)
      if r1 == r2 and c2 < c1 then c1, c2 = c2, c1 end
      pair(rnd(ids) + 1, r1, c1, r2, c2, extra)
    elseif op < 11 then
      api.nvim_buf_set_extmark(buf, ns, rnd(n), rnd(20), { id = rnd(ids) + 1, strict = false })
    elseif op < 14 then
      api.nvim_buf_del_extmark(buf, ns, rnd(ids) + 1)
    elseif op == 14 then
      local r = rnd(n)
      api.nvim_buf_set_lines(buf, r, math.min(n, r + rnd(4)), false, n < 60 and { 'n1', 'n2 abc', 'n3', 'n4' } or { 'new abcdef' })
    elseif op == 15 then
      local r = rnd(n)
      local len = #api.nvim_buf_get_lines(buf, r, r + 1, false)[1]
      local c = rnd(len + 1)
      api.nvim_buf_set_text(buf, r, c, r, math.min(len, c + rnd(5)), rnd(2) == 0 and { 'ab', 'cd' } or { 'abc' })
    elseif op == 16 then
      local r = rnd(n)
      api.nvim_buf_clear_namespace(buf, ns, r, r + rnd(5))
    elseif op == 17 then
      vim.cmd('silent! undo')
    elseif op == 18 then
      vim.cmd('silent! redo')
    else
      vim.cmd(('silent! %dmove %d'):format(rnd(n) + 1, rnd(n)))
    end
    if step % 40 == 0 then snap(('random %d %d'):format(s, step)) end
  end
end

local f = assert(io.open(out_path, 'w'))
f:write(vim.json.encode(result))
f:close()
vim.cmd('qa!')
"""


def run(binary: Path, tmp: Path, tag: str) -> list[dict]:
    home = tmp / tag
    home.mkdir()
    script = home / "matrix.lua"
    script.write_text(SCRIPT)
    out = home / "out.json"
    env = {k: v for k, v in os.environ.items() if k not in ("VIMRUNTIME", "VIM", "NVIM")}
    for var in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME"):
        env[var] = str(home / var)
    if binary != ORACLE.resolve():
        env["VIMRUNTIME"] = str(ROOT / "runtime")
    done = subprocess.run(
        [str(binary), "--clean", "-n", "--headless", "-l", str(script), str(out)],
        cwd=home,
        env=env,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=600,
    )
    if done.returncode != 0 or not out.is_file():
        raise SystemExit(f"FAIL {tag} rc={done.returncode}\n{done.stdout[-2000:]}\n{done.stderr[-4000:]}")
    return json.loads(out.read_text())


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit(f"usage: {sys.argv[0]} BINARY")
    binary = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory(prefix="marktree-matrix-") as directory:
        tmp = Path(directory)
        want = run(ORACLE.resolve(), tmp, "nvim")
        got = run(binary, tmp, "rvim")
    if len(want) != len(got):
        raise SystemExit(f"FAIL {len(got)} snapshots, nvim has {len(want)}")
    bad = [(a, b) for a, b in zip(want, got) if a != b]
    for a, b in bad[:5]:
        print(f"DIFF {a['name']}\n  nvim {a}\n  rvim {b}")
    if bad:
        raise SystemExit(f"FAIL {len(bad)} of {len(want)} snapshots differ from nvim 0.12.6")
    print(f"PASS marktree_operation_matrix_parity ({len(want)} snapshots match nvim 0.12.6)")


if __name__ == "__main__":
    main()
