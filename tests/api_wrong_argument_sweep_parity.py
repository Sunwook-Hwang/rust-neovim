#!/usr/bin/env python3
"""Every vim.api function refuses a wrong argument with the text of nvim 0.12.6.

For each function that nvim_get_api_info() lists, one argument at a time gets a value that its
converter must refuse, while the others are right: so no function body runs. Tables mix array and
dict parts, hold a value without an API type at some depth, or have a key that the options do not
know. The number of arguments is wrong once, too. Each call also runs between two others that
collect garbage, so that a value kept by a failed call would be seen.

The RPC server reads its arguments with other code. It gets the same functions, and the ones that
only a remote client may call, over a channel of the editor to itself.

Usage: api_wrong_argument_sweep_parity.py [rvi-binary]
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = r"""
local thread = coroutine.create(function() end)
local right = { Integer = 0, Float = 0.5, Boolean = true, String = '', Array = {}, Dict = vim.empty_dict(),
  Object = 0, LuaRef = print, Buffer = 0, Window = 0, Tabpage = 0 }
local deep = { { { thread } } }
local wrong = {
  number = { 'x', '1', true, print, thread, {}, { 1 }, vim.NIL },
  String = { 1, true, print, thread, {}, { 'x' }, vim.NIL },
  Array = { 1, 'x', true, print, thread, { a = 1 }, { 1, a = 2 }, { thread }, { 1, 2, { a = thread } }, deep, vim.NIL },
  Dict = { 1, 'x', true, print, thread, { 1 }, { 1, a = 2 }, { a = thread }, { b = deep }, vim.NIL },
  Object = { thread, { 1, a = 2 }, { a = { thread } }, deep, io.stdout },
}
local options = { 1, 'x', true, print, thread, { 1 }, { [1.5] = 1 }, { [''] = 1 }, { no_such_key = 1 }, { ['a\0b'] = 1 } }
for _, key in ipairs({ 'buf', 'buffer', 'win', 'scope', 'filetype', 'clear', 'desc', 'callback', 'pattern', 'group',
  'event', 'id', 'data', 'force', 'range', 'mods', 'magic', 'cmd', 'args', 'relative', 'border', 'title', 'row',
  'width', 'virt_text', 'hl_group', 'end_row', 'fg', 'link', 'cterm', 'url', 'nargs', 'complete', 'types', 'info',
  'limit', 'details', 'output', 'verbose', 'kind', 'on_input', 'on_line', 'highlights', 'fillchar', 'noremap' }) do
  options[#options + 1] = { [key] = thread }
  options[#options + 1] = { [key] = { 1, a = { thread } } }
end
local function kind_of(type)
  if type:match('^Array') or type:match('^Tuple') then return 'Array' end
  if type:match('^DictAs') or type:match('^DictOf') or type == 'Dict' then return 'Dict' end
  if type:match('^Dict') then return 'options' end
  if type:match('^Enum') or type:match('^Union') then return 'Object' end
  return type
end
local source = vim.json.decode(vim.env.PARITY_FUNCTIONS)
local rows = {}
local function call(name, args, count)
  local ok, err = pcall(vim.api[name], unpack(args, 1, count))
  rows[#rows + 1] = name .. ' ' .. tostring(ok) .. ' ' .. tostring(err):gsub('0x%x+', 'PTR')
end
for _, fn in ipairs(source) do
  local name, kinds = fn[1], {}
  if vim.api[name] then
    local args = {}
    for i, type in ipairs(fn[2]) do
      kinds[i] = kind_of(type)
      args[i] = kinds[i] == 'options' and {} or right[kinds[i]]
      if args[i] == nil then rows[#rows + 1] = name .. ' has a type without a value: ' .. type end
    end
    call(name, args, #kinds + 1)
    for i, kind in ipairs(kinds) do
      local values = wrong[kind]
      if kind == 'options' then values = options end
      if kind == 'Integer' or kind == 'Float' or kind == 'Buffer' or kind == 'Window' or kind == 'Tabpage' then
        values = wrong.number
      end
      for _, value in ipairs(values or {}) do
        local bad = vim.list_extend({}, args)
        bad[i] = value
        call(name, bad, #kinds)
      end
    end
    collectgarbage()
  else
    rows[#rows + 1] = name .. ' is not in vim.api'
  end
end

local channel = vim.fn.sockconnect('pipe', vim.v.servername, { rpc = true })
assert(channel > 0)
local refused = {
  number = { 'x', true, { 1 }, vim.NIL }, String = { 1, true, { 'x' }, vim.NIL }, Boolean = { 'x', { 1 }, vim.NIL },
  Array = { 1, 'x', true, { a = 1 }, vim.NIL }, Dict = { 1, 'x', true, { 1 }, vim.NIL },
}
local remote_options = { 1, 'x', true, { 1 }, { no_such_key = 1 }, { [''] = 1 }, { ['a\0b'] = 1 } }
for _, key in ipairs({ 'buf', 'win', 'scope', 'clear', 'group', 'data', 'force', 'magic', 'relative', 'row', 'width',
  'virt_text', 'hl_group', 'end_row', 'fg', 'cterm', 'limit', 'details', 'output', 'verbose', 'kind', 'noremap' }) do
  remote_options[#remote_options + 1] = { [key] = { { 1.5 } } }
end
local function request(name, args)
  local ok, err = pcall(vim.rpcrequest, channel, name, unpack(args))
  rows[#rows + 1] = 'rpc ' .. name .. ' ' .. tostring(ok) .. ' ' .. (ok and type(err) or tostring(err))
end
request('nvim_no_such_function', {})
request('', {})
for _, fn in ipairs(source) do
  local name, kinds, args = fn[1], {}, {}
  for i, type in ipairs(fn[2]) do
    kinds[i] = kind_of(type)
    args[i] = kinds[i] == 'options' and vim.empty_dict() or kinds[i] == 'LuaRef' and 1 or right[kinds[i]]
  end
  -- The answer of nvim_get_mode waits until the editor waits for input.
  if name ~= 'nvim_get_mode' then request(name, vim.list_extend({ 1 }, args)) end
  for i, kind in ipairs(kinds) do
    local values = kind == 'options' and remote_options or refused[kind]
    if kind == 'Integer' or kind == 'Float' or kind == 'Buffer' or kind == 'Window' or kind == 'Tabpage' then
      values = refused.number
    end
    for _, value in ipairs(values or {}) do
      local bad = vim.list_extend({}, args)
      bad[i] = value
      request(name, bad)
    end
  end
end
local out = assert(io.open(vim.env.PARITY_OUT, 'w'))
out:write(vim.json.encode(rows)) out:close()
vim.cmd('qa!')
"""
LIST = """
local rows = {}
for _, f in ipairs(vim.fn.api_info().functions) do
  local types = {}
  for i, p in ipairs(f.parameters) do types[i] = p[1] end
  rows[#rows + 1] = { f.name, #types > 0 and types or vim.empty_dict() }
end
local out = assert(io.open(vim.env.PARITY_OUT, 'w'))
out:write(vim.json.encode(rows)) out:close()
vim.cmd('qa!')
"""


def run(binary: Path, tmp: Path, tag: str, script: str, functions: str = "[]") -> str:
    work = tmp / tag
    work.mkdir()
    probe, out = tmp / f"{tag}.lua", tmp / f"{tag}.out"
    probe.write_text(script, encoding="utf-8")
    end = subprocess.run(
        [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", probe],
        cwd=work, env=editor_env(binary, work, PARITY_OUT=str(out), PARITY_FUNCTIONS=functions),
        stdin=subprocess.DEVNULL, capture_output=True, timeout=120, check=False,
    )
    assert out.exists(), f"{tag} ended early ({end.returncode}): {end.stderr[-2000:]!r}"
    return out.read_text(encoding="utf-8", errors="surrogateescape")


def main() -> None:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    oracle = pinned_nvim()
    with tempfile.TemporaryDirectory(prefix="parity-") as name:
        tmp = Path(name)
        functions = run(oracle, tmp, "list", LIST)
        want = json.loads(run(oracle, tmp, "nvim", SCRIPT, functions))
        have = json.loads(run(binary, tmp, "rvim", SCRIPT, functions))
    differ = [f"nvim: {w}\n  rvim: {h}" for w, h in zip(want, have) if w != h]
    assert not differ, f"{len(differ)} of {len(want)} calls differ:\n" + "\n".join(differ[:20])
    assert len(want) == len(have) and len(want) > 2000, (len(want), len(have))
    ran = [row for row in want if " true " in row]
    remote = [row for row in want if row.startswith("rpc ")]
    print(f"api_wrong_argument_sweep_parity: {len(want)} calls equal, {len(ran)} of them were accepted, "
          f"{len(remote)} went over a channel")


if __name__ == "__main__":
    main()
