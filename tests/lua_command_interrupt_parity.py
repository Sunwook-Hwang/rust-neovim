#!/usr/bin/env python3
"""#133: a Ctrl-C during vim.cmd / nvim_exec2 / nvim_cmd / nvim_command reports "Keyboard interrupt".

Upstream's cause_errthrow ignores the interrupt message only when it is the `e_interr` string
itself. rvim emitted its own "Interrupted" literal (end of sourcing, :substitute, :sort, :print),
which dropped the pending interrupt so the API reported "Vim:Interrupted". Covers :sleep through
four API entries and literal/regex :substitute interrupted from on_bytes, with the buffer result.
#134: the same applies to Ctrl-C inside :global/:vglobal under try/catch.
An ordinary :echoerr with the same text still raises a catchable Ex error.
Usage: lua_command_interrupt_parity.py RVIM [NVIM_ORACLE]
"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

CASE = r"""
local a = vim.api
local rows = {}
local function record(name, callback)
  local ok, err = pcall(callback)
  rows[#rows + 1] = { name, ok, ok and '' or (tostring(err):gsub('^.-:%d+: ', '')) }
end
for _, entry in ipairs({
  { 'vim.cmd', function(c) vim.cmd(c) end },
  { 'nvim_exec2', function(c) a.nvim_exec2(c, {}) end },
  { 'nvim_exec2 output', function(c) a.nvim_exec2(c, { output = true }) end },
  { 'nvim_cmd', function(c) a.nvim_cmd(a.nvim_parse_cmd(c, {}), {}) end },
  { 'nvim_command', function(c) a.nvim_command(c) end },
}) do
  record(entry[1] .. ' normal', function() entry[2]('sleep 1m') end)
  vim.defer_fn(function() a.nvim_input(string.char(3)) end, 30)
  record(entry[1] .. ' interrupted', function() entry[2]('sleep 2000m') end)
end
for _, pattern in ipairs({ 'cat', '[c]at' }) do
  vim.cmd('enew!')
  local buf = a.nvim_get_current_buf()
  a.nvim_buf_set_lines(buf, 0, -1, false, { 'cat alpha', 'cat beta', 'cat gamma' })
  local calls = 0
  a.nvim_buf_attach(buf, false, { on_bytes = function()
    calls = calls + 1
    if calls == 1 then a.nvim_input(string.char(3)) end
  end })
  record(':s ' .. pattern, function() vim.cmd('%s/' .. pattern .. '/dog/g') end)
  rows[#rows][4] = table.concat(a.nvim_buf_get_lines(buf, 0, -1, false), ',')
end
-- #134: Ctrl-C inside :global / :vglobal is a catchable Vim:Interrupt and the script continues
for _, g in ipairs({ 'g/cat/s/cat/dog/', 'v/zzz/s/cat/dog/' }) do
  vim.cmd('enew!')
  local buf = a.nvim_get_current_buf()
  a.nvim_buf_set_lines(buf, 0, -1, false, { 'cat alpha', 'cat beta', 'cat gamma' })
  local calls = 0
  a.nvim_buf_attach(buf, false, { on_bytes = function()
    calls = calls + 1
    if calls == 1 then a.nvim_input(string.char(3)) end
  end })
  vim.g.r = {}
  record(g, function()
    a.nvim_exec2(table.concat({
      'try', '  ' .. g, 'catch /^Vim:Interrupt$/', "  let g:r += ['caught']",
      'finally', "  let g:r += ['finally']", 'endtry', "let g:r += ['after']" }, "\n"), {})
  end)
  rows[#rows][4] = table.concat(vim.g.r, ',')
end
record('echoerr Interrupted', function() a.nvim_exec2('echoerr "Interrupted"', {}) end)
vim.g.echoerr_exception = nil
record('catch echoerr Interrupted', function()
  a.nvim_exec2([[
    try
      echoerr "Interrupted"
    catch /^Vim(echoerr):Interrupted$/
      let g:echoerr_exception = v:exception
    endtry
  ]], {})
end)
rows[#rows][4] = vim.g.echoerr_exception
io.stdout:write(vim.json.encode(rows))
"""

EXPECTED = json.loads(r"""[["vim.cmd normal", true, ""], ["vim.cmd interrupted", false, "Keyboard interrupt"], ["nvim_exec2 normal", true, ""], ["nvim_exec2 interrupted", false, "Keyboard interrupt"], ["nvim_exec2 output normal", true, ""], ["nvim_exec2 output interrupted", false, "Keyboard interrupt"], ["nvim_cmd normal", true, ""], ["nvim_cmd interrupted", false, "Keyboard interrupt"], ["nvim_command normal", true, ""], ["nvim_command interrupted", false, "Keyboard interrupt"], [":s cat", false, "Keyboard interrupt", "dog alpha,cat beta,cat gamma"], [":s [c]at", false, "Keyboard interrupt", "dog alpha,cat beta,cat gamma"], ["g/cat/s/cat/dog/", true, "", "caught,finally,after"], ["v/zzz/s/cat/dog/", true, "", "caught,finally,after"]]""")
EXPECTED.extend([
    ["echoerr Interrupted", False, "nvim_exec2(), line 1: Vim(echoerr):Interrupted"],
    ["catch echoerr Interrupted", True, "", "Vim(echoerr):Interrupted"],
])



def run(binary: str):
    with tempfile.TemporaryDirectory(prefix="lua-cmd-interrupt-") as tmp:
        Path(tmp, "case.lua").write_text(CASE)
        r = subprocess.run([binary, "--clean", "--headless", "-i", "NONE", "-n", "-l", "case.lua"], env=editor_env(binary), cwd=tmp,
                           capture_output=True, text=True, timeout=60, stdin=subprocess.DEVNULL)
        try:
            return json.loads(r.stdout)
        except ValueError:
            return f"<no json rc={r.returncode} out={r.stdout[:300]!r} err={r.stderr[:300]!r}>"


def main() -> int:
    rvim = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim")
    got = run(rvim)
    ok = got == EXPECTED
    print(f"[{'OK' if ok else 'FAIL'}] rvim Lua command interrupt: {got}")
    if len(sys.argv) > 2 and Path(sys.argv[2]).exists():
        want = run(sys.argv[2])
        same = want == EXPECTED
        print(f"[{'OK' if same else 'FAIL'}] nvim oracle matches the expectation" + ("" if same else f": {want}"))
        ok = ok and same
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
