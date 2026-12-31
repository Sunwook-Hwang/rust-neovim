#!/usr/bin/env python3
"""The life of diagnostics equals nvim 0.12.6: set, show, hide, enable, reset, get and count in any order (#614, #615).

nvim keeps one table, buffer -> namespace -> list. A buffer gets its entry when a function looks at it, with or
without diagnostics, and hide(), enable(false) and reset() without a buffer walk these entries. set() stores the
list before it places the extmarks, which raises for some positions. After every step this compares the
result or error, the DiagnosticChanged events, the lists of all buffers and every extmark.
usage: diagnostic_lifecycle_parity.py [binary]
"""

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
SEQUENCES = 400

SCRIPT = r"""
local api, D = vim.api, vim.diagnostic
local dir, sequences = arg[1], tonumber(arg[2])
local out, events = {}, {}
local state = 614
local function pick(n)
  state = (state * 1103515245 + 12345) % 2147483648
  return math.floor(state / 65536) % n + 1
end
local function one(list) return list[pick(#list)] end

-- LuaJIT orders string keys anew in every process, so nvim calls the handlers in any order. One order here.
local all_pairs = pairs
function _G.pairs(t)
  if t ~= D.handlers then return all_pairs(t) end
  local names, i = { 'underline', 'signs', 'virtual_lines', 'virtual_text' }, 0
  return function()
    i = i + 1
    return names[i], t[names[i]]
  end
end

local function item(d)
  return table.concat({ d.message, tostring(d.lnum), tostring(d.col), tostring(d.end_lnum), tostring(d.end_col),
    tostring(d.severity), tostring(d._extmark_id) }, ',')
end
local function list_text(list)
  local items = {}
  for i, d in ipairs(list) do items[i] = item(d) end
  return '[' .. table.concat(items, ' ') .. ']'
end
local function text(value)
  if type(value) ~= 'table' then return tostring(value) end
  if value[1] and type(value[1]) == 'table' then return list_text(value) end
  local items = {}
  for k, v in pairs(value) do items[#items + 1] = tostring(k) .. '=' .. tostring(v) end
  return '{' .. table.concat(items, ' ') .. '}'
end
local function watch()
  api.nvim_create_autocmd('DiagnosticChanged', {
    group = api.nvim_create_augroup('lifecycle', {}),
    callback = function(args) events[#events + 1] = args.buf .. text(args.data.diagnostics) end,
  })
end
local function marks()
  local names = vim.tbl_keys(api.nvim_get_namespaces())
  table.sort(names)
  local found = {}
  for _, buf in ipairs(api.nvim_list_bufs()) do
    for _, name in ipairs(names) do
      for _, mark in ipairs(api.nvim_buf_get_extmarks(buf, api.nvim_get_namespaces()[name], 0, -1, { details = true })) do
        mark[4].ns_id = nil
        found[#found + 1] = buf .. ':' .. name .. vim.inspect(mark, { newline = '', indent = '' })
      end
    end
  end
  return table.concat(found, ' ')
end

-- The namespaces made since the last step, in the order of their ids: it decides the order of nvim's tables.
local known = {}
local function new_namespaces()
  local new = {}
  for name, id in pairs(api.nvim_get_namespaces()) do
    if not known[name] then new[#new + 1] = id .. '=' .. name end
    known[name] = true
  end
  table.sort(new)
  return table.concat(new, ' ')
end

-- One step: what it gives, the events it sends and what is left. Nothing here looks at a single buffer.
local function step(name, fn, ...)
  events = {}
  local ok, value = pcall(fn, ...)
  value = ok and text(value) or 'error ' .. tostring(value):gsub('%S*%.lua:%d+: ', ''):gsub('\nstack traceback:.*', '')
  out[#out + 1] = ('%s -> %s | %s | %s %s | %s | %s'):format(
    name, value, table.concat(events, ' '), text(D.get()), text(D.count()), new_namespaces(), marks()):gsub('\n', '\\n')
end

local messages = 0
local function diagnostic()
  messages = messages + 1
  return {
    lnum = one({ 0, 0, 1, 2, 99, -1 }), col = one({ 0, 0, 2, 9 }),
    end_lnum = one({ false, false, 0, 1, 99 }) or nil, end_col = one({ false, 0, 3 }) or nil,
    severity = one({ 1, 2, 3, 4 }), message = 'm' .. messages, source = one({ 'a', 'b' }),
  }
end
local function diagnostics(buf, ns)
  local list = {}
  for i = 1, pick(4) - 1 do
    list[i] = diagnostic()
    if ns then
      list[i].bufnr, list[i].namespace = buf, ns
      list[i].end_lnum, list[i].end_col = list[i].end_lnum or list[i].lnum, list[i].end_col or list[i].col
    end
  end
  return list
end

-- What a language server sends: rvim has a way of its own for it.
local function published()
  local list = {}
  for i = 1, pick(4) - 1 do
    messages = messages + 1
    list[i] = {
      range = {
        start = { line = one({ 0, 1, 2, 99 }), character = one({ 0, 2, 9 }) },
        ['end'] = { line = one({ 0, 0, 1, 99 }), character = one({ 0, 0, 3 }) },
      },
      severity = pick(4), message = 'm' .. messages, source = 'server',
    }
  end
  return list
end

local function sequence(number)
  D.enable(true)
  D.reset()
  vim.cmd('silent! %bwipeout!')
  pcall(api.nvim_del_augroup_by_name, 'lifecycle')
  D.config({ virtual_text = pick(2) == 1, virtual_lines = false, signs = true, underline = true, severity_sort = false })
  if pick(4) > 1 then watch() end
  local spaces, bufs = {}, {}
  for i = 1, 3 do spaces[i] = api.nvim_create_namespace('life' .. i) end
  for i = 1, 2 do
    bufs[i] = api.nvim_create_buf(true, false)
    api.nvim_buf_set_name(bufs[i], dir .. '/live' .. i)
    api.nvim_buf_set_lines(bufs[i], 0, -1, false, { 'alpha', 'be', '', 'delta' })
  end
  bufs[3] = vim.fn.bufadd(dir .. '/file' .. number % 2) -- not loaded
  local steps = {
    function(ns, buf) step('set', D.set, ns, buf, diagnostics()) end,
    function(ns, buf) step('set', D.set, ns, buf, diagnostics()) end,
    function(_, buf)
      local name = api.nvim_buf_is_valid(buf) and api.nvim_buf_get_name(buf) or dir .. '/gone'
      step('publish', vim.lsp.diagnostic.on_publish_diagnostics, nil,
        { uri = vim.uri_from_fname(name), diagnostics = published() }, { client_id = 1 })
    end,
    function(ns, buf) step('show list', D.show, ns, buf, diagnostics(buf, ns)) end,
    function(ns, buf) step('show list', D.show, ns, buf, diagnostics(buf, ns)) end,
    function(ns, buf) -- what a plugin does to change some of its diagnostics
      local ok, list = pcall(D.get, buf, { namespace = ns })
      step('set again', D.set, ns, buf, ok and list or {})
    end,
    function(ns, buf) step('show', D.show, one({ ns, false }) or nil, one({ buf, false }) or nil) end,
    function(ns, buf) step('hide', D.hide, one({ ns, false }) or nil, one({ buf, false, false }) or nil) end,
    function(ns, buf) step('reset', D.reset, one({ ns, false }) or nil, one({ buf, false, false }) or nil) end,
    function(ns, buf)
      local filter = { ns_id = one({ ns, false }) or nil, bufnr = one({ buf, false, false }) or nil }
      step('disable', D.enable, false, filter)
      step('enable', D.enable, true, filter)
    end,
    function(ns, buf) step('disable', D.enable, false, { ns_id = ns }) end,
    function(ns, buf) step('get', D.get, buf) end,
    function(ns, buf) step('get ns', D.get, buf, { namespace = one({ ns, { ns }, {}, spaces }) }) end,
    function(ns, buf) step('get lnum', D.get, buf, { lnum = pick(3) - 1 }) end,
    function(ns, buf) step('get severity', D.get, buf, { severity = one({ 'ERROR', 'BOGUS', { min = 2 } }) }) end,
    function(ns, buf) step('count', D.count, buf, one({ {}, { namespace = ns }, { namespace = {} }, { lnum = 1 }, { severity = 'BOGUS' } })) end,
    function(ns, buf) step('status', D.status, buf) end,
    function(ns, buf) step('next', D.get_next, { bufnr = buf }) end,
    function(ns, buf) step('insert line', api.nvim_buf_set_lines, buf, 0, 0, false, { 'new' }) end,
    function(ns, buf) step('delete line', api.nvim_buf_set_lines, buf, 0, 1, false, {}) end,
    function(ns, buf) step('load', vim.fn.bufload, buf) end,
    function(ns, buf) step('unload', vim.cmd.bunload, { buf, bang = true }) end,
    function(ns, buf) step('wipe', vim.cmd.bwipeout, { buf, bang = true }) end,
    function(ns) step('config', D.config, { virtual_text = pick(2) == 1 }, one({ ns, false }) or nil) end,
    function() step('config', D.config, { severity_sort = pick(2) == 1, virtual_lines = pick(3) == 1 }) end,
  }
  for _ = 1, 12 do one(steps)(one(spaces), one(bufs)) end
  for _, buf in ipairs(bufs) do
    step('last get', D.get, buf)
    step('last count', D.count, buf)
  end
end

vim.o.swapfile = false
for number = 1, sequences do
  out[#out + 1] = 'sequence ' .. number
  local ok, err = pcall(sequence, number)
  if not ok then out[#out + 1] = 'SCRIPT ' .. tostring(err) end
end
io.stdout:write(table.concat(out, '\n'), '\n')
vim.cmd('qa!')
"""


def answers(binary: Path, home: str, script: Path) -> list[str]:
    run = subprocess.run(
        [str(binary), "--clean", "-n", "-i", "NONE", "--headless", "-l", str(script), home, str(SEQUENCES)],
        env=editor_env(binary, home),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=300,
        check=False,
    )
    if run.returncode or run.stderr:
        print(f"{binary}: exit {run.returncode}\n{run.stderr[:2000]}")
    return run.stdout.splitlines()


def main() -> int:
    default = ROOT / "build/reovim/bin/nvim"
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else default).resolve()
    with tempfile.TemporaryDirectory(prefix="diagnostic-lifecycle-") as home:
        for i in range(2):
            (Path(home) / f"file{i}").write_text("one\ntwo\n\nfour\n")
        script = Path(home) / "t.lua"
        script.write_text(SCRIPT, encoding="utf-8")
        expected, actual = answers(ORACLE, home, script), answers(binary, home, script)
    if os.environ.get("KEEP"):
        Path(os.environ["KEEP"] + ".nvim").write_text("\n".join(expected))
        Path(os.environ["KEEP"] + ".rvim").write_text("\n".join(actual))
    wrong = [pair for pair in zip(expected, actual) if pair[0] != pair[1]]
    for want, got in wrong[:3]:
        print(f"nvim: {want[:1500]}\nrvim: {got[:1500]}")
    if wrong or len(expected) != len(actual) or len(expected) < 15 * SEQUENCES or any("SCRIPT" in x for x in expected):
        print(f"FAIL: {len(wrong)} of {len(expected)} answers differ, {len(actual)} given")
        return 1
    print(f"ok: {len(expected)} answers equal nvim's")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
