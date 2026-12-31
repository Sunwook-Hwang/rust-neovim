#!/usr/bin/env python3
"""Every function of vim.diagnostic gives nvim's result, nvim's message and nvim's stored state for wrong arguments.

rvim keeps diagnostics in a native store. What the store cannot hold or compare exactly it must leave to nvim's
own Lua code; this calls every public function with 27 values per argument, and then every query on lists the
store cannot hold (positions that are no integer, a buffer that is no handle, a namespace that does not exist).
"""
from __future__ import annotations

from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

PROBE = r"""
local D = vim.diagnostic
-- The ids decide the order in which Lua lists the namespaces of a buffer.
for i = 1, 60 do
  if vim.api.nvim_create_namespace('filler' .. i) == 60 then
    break
  end
end
local ns = vim.api.nvim_create_namespace('a')
local ns2 = vim.api.nvim_create_namespace('b')
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'one', 'two' })
local out = assert(io.open(vim.env.OUT, 'w'))
local NAN = 0 / 0
local vals = {}
for _, src in ipairs({
  'nil', '99999', '-1', '0', "'x'", 'true', '1.5', 'NAN', '{}', "{severity='x'}", "{severity={min='x'}}",
  "{severity={'x'}}", '{severity=vim.NIL}', "{namespace='x'}", '{namespace=99999}', "{lnum='x'}", '{bufnr=99999}',
  "{bufnr='x'}", '{ns_id=99999}', "{ns_id='x'}", "{pos='x'}", "{count='x'}", "{{lnum='x'}}",
  "{{lnum=0,col='x'}}", '{{lnum=0}}', '{1}', "{{lnum=0,severity='x',message=1}}",
}) do
  vals[#vals + 1] = src
end
local function value(src)
  return setfenv(assert(loadstring('return ' .. src)), { NAN = NAN, vim = vim, ns = ns, ns2 = ns2 })()
end
local function trim(t)
  return (tostring(t):gsub('\nstack traceback.*', ''):gsub('[^%s"\']*lua/vim/', 'vim/')
    :gsub('%.lua:%d+:', '.lua:N:'):gsub('_core/shared:%d+:', '_core/shared:N:')
    :gsub('_ns = %d+', '_ns = N'):gsub('0x%x+', '0x'):gsub('%s+', ' '))
end
assert(ns == 61 and ns2 == 62)
local config = vim.deepcopy(D.config())
local function clean()
  pcall(vim.cmd, 'silent! only! | silent! cclose | silent! lclose')
  pcall(D.config, vim.deepcopy(config))
  pcall(D.config, { virtual_text = false })
  pcall(D.reset)
  pcall(D.reset, nil, 0)
  pcall(D.enable, true)
end
local function call(name, srcs)
  local args = {}
  for i, src in ipairs(srcs) do
    args[i] = value(src)
  end
  vim.cmd('messages clear')
  local ok, r = pcall(function()
    return vim.deepcopy({ D[name](unpack(args, 1, #srcs)) })
  end)
  local stored = trim(vim.inspect({ pcall(D.get, nil) }))
  out:write(('%s(%s) => %s %s | %s | %s\n'):format(name, table.concat(srcs, ', '), tostring(ok),
    trim(ok and vim.inspect(r) or r), trim(vim.fn.execute('messages')), stored))
end

local function call_with_wrong_values(name)
  if D[name] then
    for _, a in ipairs(name == 'set' and { 'ns', '99999', '1.5' } or vals) do
      for _, b in ipairs(vals) do
        for _, c in ipairs(name == 'set' and vals or { 'nil' }) do
          clean()
          pcall(D.set, ns, 0, { { lnum = 0, col = 0, message = 'm' } })
          call(name, { a, b, c })
        end
      end
    end
  end
end
for _, name in ipairs({
  'set', 'get', 'count', 'status', 'show', 'hide', 'reset', 'enable', 'is_enabled', 'jump', 'get_next', 'get_prev',
  'open_float', 'setqflist', 'setloclist', 'toqflist', 'fromqflist', 'match', 'get_namespace',
  'get_namespaces', 'disable', 'is_disabled', 'goto_next', 'goto_prev', 'get_next_pos', 'get_prev_pos',
}) do
  call_with_wrong_values(name)
end

-- Lists that the native store cannot hold, alone and next to one that it holds.
local queries = {}
for _, buf in ipairs({ 'nil', '0', '1.5' }) do
  for _, opts in ipairs({
    'nil', '{lnum=0}', '{lnum=1}', '{lnum=0.5}', '{severity=1}', '{severity={min=2}}', '{namespace=ns}',
    '{namespace={ns2,ns}}', '{namespace=1.5}', '{enabled=true}', '{enabled=false}',
  }) do
    queries[#queries + 1] = { buf, opts }
  end
end
for _, item in ipairs({
  '{lnum=NAN}', '{lnum=0.5}', '{lnum=0,col=0.5}', '{lnum=0,end_lnum=0.5}', '{lnum=0,end_col=NAN}', "{lnum=0,col='x'}",
  "{lnum=0,end_lnum='x'}", '{lnum=0,end_col={}}', '{lnum=2^40}', '{lnum=0,col=-2^40}', '{lnum=0,severity=true}',
  '{lnum=0,severity=1.5}', '{lnum=0,severity=NAN}',
}) do
  for _, extra in ipairs({ false, true }) do
    clean()
    if extra then
      D.set(ns2, 0, { { lnum = 1, col = 0, message = 'plain' } })
    end
    D.set(ns, 0, { { lnum = 1, col = 1, message = 'old' } })
    call('set', { 'ns', '0', '{' .. item .. '}' })
    for _, q in ipairs(queries) do
      call('get', q)
      call('count', q)
    end
    call('get_next', {})
    call('show', { 'ns', '0' })
    call('hide', { 'ns', '0' })
    call('reset', { 'ns', '0' })
    call('set', { 'ns', '0', '{' .. item .. '}' })
    call('set', { 'ns', '0', "{{lnum=1,col=1,message='new'}}" })
    call('get', { '0' })
  end
end

-- A list that is refused leaves the old one, and its marks, as they are.
clean()
D.set(ns, 0, { { lnum = 0, col = 1, message = 'old' } })
local location = D.get_namespace(ns).user_data.location_ns
call('set', { 'ns', '0', "{{lnum=0},{lnum='x'}}" })
out:write(trim(vim.inspect(#vim.api.nvim_buf_get_extmarks(0, location, 0, -1, {}))) .. '\n')

-- An unloaded buffer: the positions are looked at when it is read.
-- One display handler only: which comes first is the order of a Lua table with string keys.
clean()
D.config({ signs = false, virtual_text = false })
local unloaded = vim.fn.bufadd(vim.env.OUT .. '.txt')
out:write(tostring(pcall(D.set, ns, unloaded, { { lnum = 0.5, message = 'm' } })), '\n')
out:write(trim(vim.inspect(D.get(unloaded))) .. '\n')
out:write(trim(select(2, pcall(vim.cmd, 'buffer ' .. unloaded))) .. '\n')
vim.cmd('silent! bwipeout! ' .. unloaded)
out:write(trim(vim.inspect(D.get())) .. '\n')

-- Last: an option that is no option stays set.
-- Which of several is reported is the order of a Lua table.
local trim_all = trim
trim = function(t)
  return (trim_all(t):gsub('Unexpected option type: [^|]*', 'Unexpected option type'))
end
call_with_wrong_values('config')
out:write('end\n')
out:close()
"""


def run(binary: Path, home: Path) -> list[str]:
    home.mkdir()
    out = home / "out"
    (home / "out.txt").write_text("one\n")
    (home / "probe.lua").write_text(PROBE)
    result = subprocess.run(
        [str(binary), "--clean", "--headless", "-n", "-c", "luafile probe.lua", "-c", "qa!"],
        env=editor_env(binary, home, OUT=str(out)), cwd=home, capture_output=True, text=True, timeout=400,
    )
    lines = out.read_text(errors="replace").replace(str(home), "HOME").splitlines() if out.exists() else []
    assert lines and lines[-1] == "end", f"{binary}: the probe did not finish: {result.stderr[-2000:]}"
    return lines


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory() as directory:
        tmp = Path(directory).resolve()
        expected = run(pinned_nvim(), tmp / "nvim")
        actual = run(binary, tmp / "rvim")
    different = [(e, a) for e, a in zip(expected, actual) if e != a]
    for e, a in different[:10]:
        print(f"nvim: {e[:400]}\nrvim: {a[:400]}\n")
    assert not different and len(expected) == len(actual), f"{len(different)} of {len(expected)} calls differ"
    print(f"diagnostic_wrong_args_parity: {len(expected)} calls agree")


if __name__ == "__main__":
    main()
