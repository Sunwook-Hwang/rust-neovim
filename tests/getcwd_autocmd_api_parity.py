#!/usr/bin/env python3
"""vim.fn.getcwd() and nvim_get_autocmds()/nvim_del_autocmd() behave like nvim 0.12.6, incl. errors.

Covers the #94 repro (0-arg getcwd() reports the real process cwd after the :lcd directory is renamed),
the getcwd scope errors, nvim_get_autocmds filters and errors, and when nvim_del_autocmd() of an
already deleted id still succeeds (until the next au_cleanup point), which the delete-time compaction
of dead autocmd slots must keep.
Usage: getcwd_autocmd_api_parity.py RVIM [NVIM_ORACLE]
"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

CASE = r"""
local api, f, uv = vim.api, vim.fn, vim.uv
local out = {}
local function rec(name, fn)
  local ok, v = pcall(fn)
  if not ok then v = tostring(v):match('E%d+:.*') or tostring(v):gsub('^.-:%d+: ', '') end
  out[#out + 1] = { name, ok, v }
end
local root = uv.cwd()
local function rel(p) return (p:gsub('^' .. vim.pesc(root), '<root>')) end

-- getcwd, #94 first: a renamed :lcd directory
vim.cmd.lcd('before')
assert(uv.fs_rename(root .. '/before', root .. '/after'))
rec('94 getcwd()', function() return rel(f.getcwd()) end)
rec('94 getcwd(0)', function() return rel(f.getcwd(0)) end)
rec('94 uv.cwd', function() return rel(uv.cwd()) end)
vim.cmd.cd(root)
rec('getcwd() global', function() return rel(f.getcwd()) end)
rec('getcwd(-1)', function() return rel(f.getcwd(-1)) end)
rec('getcwd(-1,-1)', function() return rel(f.getcwd(-1, -1)) end)
vim.cmd.tcd('after')
rec('getcwd() after tcd', function() return rel(f.getcwd()) end)
rec('getcwd(-1,0)', function() return rel(f.getcwd(-1, 0)) end)
rec('getcwd(-1) after tcd', function() return rel(f.getcwd(-1)) end)
vim.cmd.cd(root)
rec('getcwd(-2)', function() return f.getcwd(-2) end)
rec('getcwd("x")', function() return f.getcwd('x') end)
rec('getcwd(0,99)', function() return f.getcwd(0, 99) end)
rec('getcwd(99)', function() return f.getcwd(99) end)
rec('getcwd(0,-1)', function() return f.getcwd(0, -1) end)

-- nvim_get_autocmds filters and errors
local g = api.nvim_create_augroup('ParityGrp', {})
local a1 = api.nvim_create_autocmd('User', { group = g, pattern = 'P1', command = 'let g:p1 = 1', desc = 'one' })
api.nvim_create_autocmd({ 'BufEnter', 'BufLeave' }, { group = g, pattern = '*.x', command = 'let g:p2 = 1' })
api.nvim_create_autocmd('User', { group = g, pattern = 'P3', once = true, command = 'let g:p3 = 1' })
local function shape(list)
  local r = {}
  for _, a in ipairs(list) do
    r[#r + 1] = table.concat({ a.event, a.pattern, a.group_name or '-', a.command or '',
      tostring(a.once), tostring(a.buflocal), a.desc or '' }, '|')
  end
  return r
end
rec('get group', function() return shape(api.nvim_get_autocmds({ group = g })) end)
rec('get group name', function() return shape(api.nvim_get_autocmds({ group = 'ParityGrp' })) end)
rec('get group+event', function() return shape(api.nvim_get_autocmds({ group = g, event = 'User' })) end)
rec('get event list', function() return shape(api.nvim_get_autocmds({ group = g, event = { 'BufLeave', 'User' } })) end)
rec('get pattern', function() return shape(api.nvim_get_autocmds({ group = g, pattern = 'P1' })) end)
rec('get id', function() return shape(api.nvim_get_autocmds({ id = a1 })) end)
rec('get bad group', function() return api.nvim_get_autocmds({ group = 'NoSuchGroup' }) end)
rec('get bad group id', function() return api.nvim_get_autocmds({ group = 99999 }) end)
rec('get bad group type', function() return api.nvim_get_autocmds({ group = {} }) end)
rec('get bad event', function() return api.nvim_get_autocmds({ event = 'NoSuchEvent' }) end)
rec('get pattern+buffer', function() return api.nvim_get_autocmds({ pattern = 'x', buffer = 0 }) end)
rec('get bad buffer', function() return api.nvim_get_autocmds({ buffer = 99999 }) end)

-- nvim_del_autocmd: a deleted id still deletes "successfully" until the next au_cleanup point
local function try(fn) local ok, e = pcall(fn); return ok and 'ok' or (tostring(e):gsub('^.-:%d+: ', '')) end
local d = api.nvim_create_autocmd('User', { group = g, pattern = 'D', command = 'let g:d = 1' })
local seq = { try(function() api.nvim_del_autocmd(d) end), try(function() api.nvim_del_autocmd(d) end) }
for _ = 1, 50 do api.nvim_del_autocmd(api.nvim_create_autocmd('User', { group = g, pattern = 'T', command = '' })) end
seq[#seq + 1] = try(function() api.nvim_del_autocmd(d) end)
seq[#seq + 1] = #api.nvim_get_autocmds({ group = g, event = 'User' })
seq[#seq + 1] = #api.nvim_get_autocmds({ id = d })
api.nvim_exec_autocmds('User', { pattern = 'NoMatch' })
seq[#seq + 1] = try(function() api.nvim_del_autocmd(d) end)
seq[#seq + 1] = try(function() api.nvim_del_autocmd(424242) end)
seq[#seq + 1] = try(function() api.nvim_del_autocmd(0) end)
seq[#seq + 1] = try(function() api.nvim_del_autocmd(-1) end)
-- deleting from inside a running autocmd (no compaction while busy)
local inner = {}
local self_id
self_id = api.nvim_create_autocmd('User', { group = g, pattern = 'Self', callback = function()
  inner[#inner + 1] = try(function() api.nvim_del_autocmd(self_id) end)
  inner[#inner + 1] = try(function() api.nvim_del_autocmd(self_id) end)
  inner[#inner + 1] = #api.nvim_get_autocmds({ group = g, pattern = 'Self' })
end })
api.nvim_exec_autocmds('User', { pattern = 'Self' })
inner[#inner + 1] = try(function() api.nvim_del_autocmd(self_id) end)
seq[#seq + 1] = table.concat(inner, ',')
-- a fired once-autocmd is removed at the end of the event (au_cleanup there)
local once = api.nvim_get_autocmds({ group = g, pattern = 'P3' })[1].id
api.nvim_exec_autocmds('User', { pattern = 'P3' })
seq[#seq + 1] = try(function() api.nvim_del_autocmd(once) end)
seq[#seq + 1] = vim.g.p3
out[#out + 1] = { 'del sequence', true, seq }
-- #1492 review: an event whose only autocmd is dead still dispatches and runs au_cleanup
do
  local dead = {}
  local id = api.nvim_create_autocmd('ShellFilterPost', { callback = function() error('deleted callback ran') end })
  api.nvim_del_autocmd(id)
  dead[#dead + 1] = #api.nvim_get_autocmds({ event = 'ShellFilterPost' })
  dead[#dead + 1] = tostring(pcall(api.nvim_del_autocmd, id))
  api.nvim_exec_autocmds('ShellFilterPost', { modeline = false })
  local ok, err = pcall(api.nvim_del_autocmd, id)
  dead[#dead + 1] = tostring(ok) .. ':' .. tostring(err)
  out[#out + 1] = { 'dead-only dispatch', true, dead }
end
io.stdout:write(vim.json.encode(out))
"""

EXPECTED = json.loads(r"""[["94 getcwd()", true, "<root>/after"], ["94 getcwd(0)", true, "<root>/before"], ["94 uv.cwd", true, "<root>/after"], ["getcwd() global", true, "<root>"], ["getcwd(-1)", true, "<root>"], ["getcwd(-1,-1)", true, "<root>"], ["getcwd() after tcd", true, "<root>/after"], ["getcwd(-1,0)", true, "<root>/after"], ["getcwd(-1) after tcd", true, "<root>/after"], ["getcwd(-2)", false, "E474: Invalid argument"], ["getcwd(\"x\")", false, "E474: Invalid argument"], ["getcwd(0,99)", false, "E5000: Cannot find tab number."], ["getcwd(99)", false, "E5002: Cannot find window number."], ["getcwd(0,-1)", false, "E5001: Higher scope cannot be -1 if lower scope is >= 0."], ["get group", true, ["BufEnter|*.x|ParityGrp|let g:p2 = 1|false|false|", "BufLeave|*.x|ParityGrp|let g:p2 = 1|false|false|", "User|P1|ParityGrp|let g:p1 = 1|false|false|one", "User|P3|ParityGrp|let g:p3 = 1|true|false|"]], ["get group name", true, ["BufEnter|*.x|ParityGrp|let g:p2 = 1|false|false|", "BufLeave|*.x|ParityGrp|let g:p2 = 1|false|false|", "User|P1|ParityGrp|let g:p1 = 1|false|false|one", "User|P3|ParityGrp|let g:p3 = 1|true|false|"]], ["get group+event", true, ["User|P1|ParityGrp|let g:p1 = 1|false|false|one", "User|P3|ParityGrp|let g:p3 = 1|true|false|"]], ["get event list", true, ["BufLeave|*.x|ParityGrp|let g:p2 = 1|false|false|", "User|P1|ParityGrp|let g:p1 = 1|false|false|one", "User|P3|ParityGrp|let g:p3 = 1|true|false|"]], ["get pattern", true, ["User|P1|ParityGrp|let g:p1 = 1|false|false|one"]], ["get id", true, ["User|P1|ParityGrp|let g:p1 = 1|false|false|one"]], ["get bad group", false, "Invalid 'group': 'NoSuchGroup'"], ["get bad group id", false, "Invalid 'group': 99999"], ["get bad group type", false, "Invalid 'group': expected String or Integer, got Array"], ["get bad event", false, "Invalid 'event': 'NoSuchEvent'"], ["get pattern+buffer", false, "Conflict: 'pattern' not allowed with 'buf'"], ["get bad buffer", false, "Invalid buffer id: 99999"], ["del sequence", true, ["ok", "ok", "ok", 2, 0, "Failed to delete autocmd", "Failed to delete autocmd", "Invalid autocmd id: 0", "Invalid autocmd id: -1", "ok,ok,0,Failed to delete autocmd", "Failed to delete autocmd", 1]], ["dead-only dispatch", true, [0, "true", "false:Failed to delete autocmd"]]]""")


def run(binary: str):
    with tempfile.TemporaryDirectory(prefix="cwdau-") as tmp:
        Path(tmp, "before").mkdir()
        Path(tmp, "case.lua").write_text(CASE)
        r = subprocess.run([binary, "--clean", "--headless", "-i", "NONE", "-n", "-l", "case.lua"],
                           env=editor_env(binary), cwd=os.path.realpath(tmp), capture_output=True, text=True, timeout=30,
                           stdin=subprocess.DEVNULL)
        try:
            return json.loads(r.stdout)
        except ValueError:
            return f"<no json rc={r.returncode} out={r.stdout[:300]!r} err={r.stderr[:300]!r}>"


def main() -> int:
    rvim = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim")
    got = run(rvim)
    ok = True
    if not isinstance(got, list):
        print(f"[FAIL] rvim: {got}")
        return 1
    for g, w in zip(got, EXPECTED):
        if g != w:
            ok = False
            print(f"[FAIL] {w[0]}: got {g[1:]} want {w[1:]}")
    if len(got) != len(EXPECTED):
        ok = False
        print(f"[FAIL] {len(got)} results, want {len(EXPECTED)}")
    if len(sys.argv) > 2 and Path(sys.argv[2]).exists():
        want = run(sys.argv[2])
        if want != EXPECTED:
            ok = False
            print(f"[FAIL] nvim oracle differs from the embedded expectation: {want}")
    print(f"[{'OK' if ok else 'FAIL'}] getcwd/autocmd API parity ({len(EXPECTED)} cases)")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
