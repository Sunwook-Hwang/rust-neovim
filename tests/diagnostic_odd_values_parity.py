#!/usr/bin/env python3
# mode: positional-binary (binary under test is argv[1])
"""vim.diagnostic with values of every kind, as in nvim 0.12.6: what it returns, draws and refuses.

rvim keeps and draws diagnostics in Rust. Where it cannot hold or draw a value exactly, the Lua code of
nvim has to run, with nothing changed before: a value that was repaired in silence is an error that
nvim gives and rvim does not. A generator makes diagnostics (from `set()` and from a language server),
options and queries of valid and of odd values, and changes what goes in and what comes out; after each
step the results, errors, events and extmarks are compared, with the tables that two places share.

usage: diagnostic_odd_values_parity.py <binary> [first seed [seeds [show]]]
"""

from __future__ import annotations

import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from tempfile import TemporaryDirectory

from _editor_env import editor_env, pinned_nvim

LUA = r"""
local api, D = vim.api, vim.diagnostic
local seed = tonumber(vim.env.SEED)
local state = seed * 7919 + 13
local function rand(n)
  state = (state * 1103515245 + 12345) % 2147483648
  return math.floor(state / 65536) % n + 1
end
local function pick(list) return list[rand(#list)] end
-- One in `n`.
local function odd(n) return rand(n) == 1 end

local out = {}
local function put(line)
  out[#out + 1] = (line:gsub('0x%x+', '0x'):gsub('[^\32-\126]', function(c) return ('\\%03d'):format(c:byte()) end))
end

-- The text of a value. A table that was seen before in the same text is only named: `<n>`.
local function text(value, names, count)
  names, count = names or {}, count or { 0 }
  local kind = type(value)
  if value == vim.NIL then return 'NIL' end
  if kind == 'string' then return ("'%s'"):format(value) end
  if kind == 'number' then return ('%.17g'):format(value) end
  if kind == 'function' or kind == 'userdata' or kind == 'thread' then return kind end
  if kind ~= 'table' then return tostring(value) end
  if names[value] then return '<' .. names[value] .. '>' end
  count[1] = count[1] + 1
  names[value] = count[1]
  local keys, parts = {}, {}
  for k in next, value do keys[#keys + 1] = k end
  table.sort(keys, function(a, b)
    if type(a) == type(b) and (type(a) == 'number' or type(a) == 'string') then return a < b end
    return type(a) .. tostring(type(a) ~= 'table' and a) < type(b) .. tostring(type(b) ~= 'table' and b)
  end)
  for i, k in ipairs(keys) do
    parts[i] = (type(k) == 'string' and k or '[' .. text(k, names, count) .. ']') .. '=' .. text(rawget(value, k), names, count)
  end
  local meta = getmetatable(value)
  return ('%d{%s}%s'):format(names[value], table.concat(parts, ','), meta and 'meta' .. text(meta, names, count) or '')
end

local function message(err)
  return (tostring(err):gsub('stack traceback:.*', ''):gsub('[^%s\']+:%d+: ', ''))
end

local shared = { x = 1, list = { 1, 2 } }
local deep = { { { { shared, shared, { shared } } } } }
local meta = { __index = { source = 'from meta', col = 1, message = 'from meta' } }
local thread = coroutine.create(function() end)
local timer = vim.uv.new_timer()

local plain_position = { 0, 0, 1, 1, 2, 2, 3, 4, 5, 6 }
local odd_position = { -1, -3, 7, 9, 40, 1000, 2.5, 0.5, 2 ^ 31, -2 ^ 31, 2 ^ 40, 0 / 0, 1 / 0, '1', 'x', true, false, {}, vim.NIL, print }
local plain_severity = { 1, 2, 3, 4, 1, 2, 3, 4, 'ERROR', 'warn', 'I', 'N' }
local odd_severity = { 0, 5, -1, 1.5, '1', 'bogus', 'E\0', true, false, {}, vim.NIL, 1e10 }
local any_value = {
  'text', '', 'a\nb', 'nul\0nul', '\255\254', '한글', 1, -7, 1.5, 2 ^ 53, 2 ^ 63, -2 ^ 63, 1e300, true, false, vim.NIL, vim.empty_dict(),
  {}, { 1, 2, 3 }, { a = 1, b = { c = 2 } }, { 1, a = 2 }, { [2] = 1 }, { [1.5] = 'x', [true] = 'y' }, shared, { shared, shared }, deep,
  setmetatable({ own = 1 }, meta), print, { print }, { [shared] = shared },
}
local bad_value = { thread, timer, { thread }, { a = { timer } }, { [timer] = 1 } }
local tags = {
  { unnecessary = true }, { deprecated = true }, { deprecated = true, unnecessary = true }, {}, { deprecated = false }, { unnecessary = 1 },
  { other = true }, { 1 }, true, 'x', 5, setmetatable({}, { __index = { deprecated = true } }), vim.NIL,
}
local how_odd = ({ 3, 12, 60 })[seed % 3 + 1]

local function position() return odd(how_odd) and pick(odd_position) or pick(plain_position) end
local function severity() return odd(how_odd) and pick(odd_severity) or pick(plain_severity) end
local function value() return odd(how_odd * 4) and pick(bad_value) or pick(any_value) end

local function diagnostic()
  local d = { lnum = position(), message = 'm' .. rand(9) }
  if not odd(4) then d.col = position() end
  if not odd(4) then d.end_col = position() end
  if odd(3) then d.end_lnum = position() end
  if not odd(5) then d.severity = severity() end
  if odd(3) then d.source = pick({ 'one', 'two' }) end
  if odd(how_odd) then d.source = value() end
  if odd(how_odd) then d.message = value() end
  if odd(3) then d.code = value() end
  if odd(4) then d._tags = pick(tags) end
  if odd(3) then d.user_data = value() end
  if odd(8) then d[pick({ 'extra', 'bufnr', 'namespace', '_extmark_id', 1, 1.5, true })] = value() end
  if odd(how_odd) then d.lnum = nil end
  if odd(how_odd) then setmetatable(d, pick({ meta, {}, { __index = function(_, k) return k == 'lnum' and 1 or nil end } })) end
  return d
end

local function diagnostics()
  local list = {}
  for i = 1, rand(6) - 1 do list[i] = diagnostic() end
  if odd(10) and list[1] then list[#list + 1] = list[1] end
  if odd(how_odd * 2) then list[#list + 1] = value() end
  if odd(how_odd * 3) then list[#list + 2] = diagnostic() end
  if odd(how_odd * 3) then return value() end
  return list
end

local function lsp_position()
  local p = { line = odd(how_odd) and pick(odd_position) or rand(6) - 1, character = odd(how_odd) and pick(odd_position) or rand(9) - 1 }
  if odd(how_odd * 3) then p[pick({ 'line', 'character' })] = nil end
  return p
end

local function lsp_diagnostic()
  local d = { range = { start = lsp_position(), ['end'] = lsp_position() }, message = 'l' .. rand(9) }
  if not odd(5) then d.severity = odd(how_odd) and pick(odd_severity) or pick({ 1, 2, 3, 4, 'Error', 'Warning', 'Information', 'Hint' }) end
  if odd(3) then d.source = pick({ 'one', 'two' }) end
  if odd(3) then d.code = pick({ 5, 'E1', 1.5 }) end
  if odd(how_odd) then d.code = value() end
  if odd(how_odd) then d.source = value() end
  if odd(how_odd) then d.message = value() end
  if odd(4) then d.tags = pick({ { 1 }, { 2 }, { 1, 2 }, { 2, 1 }, { 1, 1 }, {} }) end
  if odd(how_odd) then d.tags = pick({ { 3 }, { '1' }, { 1.5 }, { 1, nil, 2 }, { a = 1 }, { vim.NIL }, 1, 'x', vim.NIL }) end
  if odd(3) then d.data = value() end
  if odd(6) then d.relatedInformation = { { location = { uri = 'file:///x', range = d.range }, message = 'r' } } end
  if odd(6) then d.codeDescription = { href = 'x' } end
  if odd(how_odd) then setmetatable(d, pick({ meta, {} })) end
  if odd(how_odd * 3) then d[pick({ 'range', 'message' })] = nil end
  if d.range and odd(how_odd * 3) then d.range[pick({ 'start', 'end' })] = nil end
  return d
end

local odd_priority = { 70000, 65536, 65535, 65534, 65533, 0, -1, -5, 10.5, '12', 'bad', {}, true, false, 1 / 0, 0 / 0, 2 ^ 40, vim.NIL }
local function severities_of(fine, strange)
  local map = {}
  for s = 1, 4 do
    if not odd(4) then map[odd(6) and D.severity[s] or s] = odd(how_odd) and pick(strange) or pick(fine) end
  end
  if odd(how_odd * 3) then return pick({ 5, 'x', true, setmetatable({}, { __index = function() return fine[1] end }) }) end
  return map
end
local function severity_filter()
  return pick({
    function() return severity() end,
    function() return { min = severity() } end,
    function() return { max = severity() } end,
    function() return { min = severity(), max = severity() } end,
    function() return { severity(), severity() } end,
    function() return { pick({ 1, 2, 3, 4 }) } end,
    function() return pick({ {}, 7, true, print, { {} }, { min = {} }, { max = print }, setmetatable({ 1 }, meta) }) end,
  })()
end
local names = { 'NumOne', 'Num.Two', 'Error', '', 'DiagnosticError' }
local odd_names = { 1, 9999, -1, 1.5, true, false, {}, vim.NIL, 'has space', 'a\0b', '\255', ('x'):rep(250), 'ü' }
local signs = { 'E', 'W>', '', ' ', '한', '\27', 'abc', '->', 'e\204\129' }
local odd_signs = { 1, 123, 1.5, true, false, {}, vim.NIL, 'a\0b', '\255', '\255\255', 'x\0\0' }

local function signs_option()
  if odd(5) then return pick({ true, function() return true end, function() return { priority = 7 } end, function() return 5 end, function() return 'x' end, function() return false end }) end
  if odd(how_odd * 2) then return pick({ 5, 'x', vim.NIL }) end
  local o = {}
  if odd(2) then o.priority = odd(how_odd) and pick(odd_priority) or pick({ 1, 10, 12, 65532 }) end
  if odd(2) then o.text = severities_of(signs, odd_signs) end
  if odd(2) then o.numhl = severities_of(names, odd_names) end
  if odd(2) then o.linehl = severities_of(names, odd_names) end
  if odd(3) then o.severity = severity_filter() end
  if odd(how_odd * 2) then setmetatable(o, { __index = { priority = 33, severity = 1 } }) end
  return o
end
local function underline_option()
  if odd(3) then return pick({ function() return true end, function() return 5 end, function() return 'x' end, function() return false end, function() return {} end }) end
  if odd(3) then return { severity = severity_filter() } end
  return true
end
local function text_option()
  if odd(2) then return true end
  return {
    severity = odd(3) and severity_filter() or nil, source = pick({ true, 'if_many', false }), prefix = pick({ '*', function(_, i, n) return i .. '/' .. n end }),
    spacing = pick({ 0, 1, 4 }), suffix = pick({ '', '.', function(d) return type(d.code) end }), hl_mode = pick({ 'blend', 'replace' }), virt_text_pos = pick({ 'eol', 'inline', 'right_align' }),
    format = odd(3) and function(d) return '<' .. type(d.message) .. '>' end or nil, current_line = pick({ true, false }),
  }
end

-- One handler only: the order in which nvim runs several is that of `pairs()`, not the same in every process.
local shown = pick({ 'signs', 'underline', 'signs', 'underline', 'virtual_text', 'virtual_lines' })
local function options()
  local o = {}
  if odd(4) then
    -- As it is.
  elseif shown == 'signs' then
    o.signs = signs_option()
  elseif shown == 'underline' then
    o.underline = underline_option()
  elseif shown == 'virtual_text' then
    o.virtual_text = text_option()
  else
    o.virtual_lines = pick({ true, { format = function(d) return d.message and 'l' or nil end }, { current_line = true } })
  end
  if odd(3) then o.severity_sort = pick({ true, false, { reverse = true }, { reverse = false }, {}, function() return true end }) end
  if odd(how_odd * 2) then o.severity_sort = pick({ 1, 'x', { reverse = 1 }, vim.NIL, function() return 5 end }) end
  if odd(8) then o.update_in_insert = true end
  return o
end

local buffers, spaces = {}, { api.nvim_create_namespace('one'), api.nvim_create_namespace('two') }
api.nvim_create_namespace('')
local contents = { { 'hello world', '한글 text', '', 'tab\there', 'x' }, { '' }, { 'e\204\129e\204\129 composed', '\255bad', 'last' } }
for i, lines in ipairs(contents) do
  buffers[i] = vim.fn.bufadd('/buffer' .. i)
  vim.fn.bufload(buffers[i])
  vim.bo[buffers[i]].buflisted = true
  api.nvim_buf_set_lines(buffers[i], 0, -1, false, lines)
  vim.bo[buffers[i]].modified = false
end
vim.o.hidden, vim.o.swapfile = true, false
api.nvim_set_current_buf(buffers[1])
buffers[4] = vim.fn.bufadd('/not loaded')

local client = vim.lsp.start({
  name = 'server',
  offset_encoding = pick({ 'utf-8', 'utf-16', 'utf-32' }),
  cmd = function()
    return {
      request = function(method, _, callback)
        callback(nil, method == 'initialize' and { capabilities = { positionEncoding = pick({ 'utf-8', 'utf-16', 'utf-32' }) } } or nil)
        return true, 1
      end,
      notify = function() return true end,
      is_closing = function() return false end,
      terminate = function() end,
    }
  end,
}, { attach = false })
local lsp_space = vim.lsp.diagnostic.get_namespace(client)
spaces[3] = lsp_space

local names_of_tables = {}
local events = {}
if seed % 4 ~= 0 then
  api.nvim_create_autocmd('DiagnosticChanged', {
    callback = function(ev)
      events[#events + 1] = 'event ' .. text({ buf = ev.buf, file = ev.file, data = ev.data })
    end,
  })
end

local function call(name, f, ...)
  local r = { n = select('#', ...), pcall(f, ...) }
  r.n = nil
  if not r[1] then r[2] = message(r[2]) end
  put(name .. ' ' .. text(r))
  return r[1] and r[2] or nil
end

local function marks()
  for _, buf in ipairs(buffers) do
    if api.nvim_buf_is_loaded(buf) then
      for name, ns in vim.spairs(api.nvim_get_namespaces()) do
        if name:find('diagnostic') then
          for _, m in ipairs(api.nvim_buf_get_extmarks(buf, ns, 0, -1, { details = true })) do
            m[4].ns_id = nil
            put(('mark %d %s %s'):format(buf, name, text(m)))
          end
        end
      end
    end
  end
end

local function query()
  local q = {}
  if odd(2) then q.namespace = pick({ spaces[1], spaces[2], lsp_space, { spaces[2], spaces[1] }, { spaces[1], spaces[1] }, {} }) end
  if odd(how_odd) then q.namespace = pick({ 99, 1.5, 'x', false, true, { 1.5, 'x' }, 0 / 0 }) end
  if odd(3) then q.lnum = position() end
  if odd(3) then q.severity = severity_filter() end
  if odd(4) then q.enabled = pick({ true, false, 1 }) end
  if odd(how_odd * 2) then q = pick({ 5, 'x', true, setmetatable({}, { __index = { severity = 1 } }) }) end
  if odd(6) then q = nil end
  return q
end

local function some_buffer()
  if odd(how_odd * 2) then return pick({ 0, 99, -1, 1.5 }) end
  return pick(buffers)
end
local function some_space() return odd(how_odd * 4) and pick({ 99, 0, -1, 1.5 }) or pick(spaces) end

-- Changes a table that went in or came out.
local function change(t)
  if type(t) ~= 'table' then return end
  local d = pick({ t, t[1], t[2], t[3] })
  if type(d) ~= 'table' then return end
  local key = pick({ 'lnum', 'col', 'end_col', 'severity', 'message', 'source', 'code', 'user_data', '_tags', 'extra', 'end_lnum' })
  local new = pick({ function() return position() end, function() return value() end, function() return nil end })()
  rawset(d, key, new)
  if type(d.user_data) == 'table' and odd(2) then rawset(d.user_data, 'changed', #out) end
end

local kept = {}
local last_get
local steps
steps = {
  set = function()
    local list = diagnostics()
    kept[#kept + 1] = list
    call('set', D.set, some_space(), some_buffer(), list, odd(3) and options() or nil)
    if type(list) == 'table' then put('went in ' .. text(list)) end
  end,
  lsp = function()
    local list = {}
    for i = 1, rand(6) - 1 do list[i] = lsp_diagnostic() end
    if odd(how_odd * 3) then list[#list + 1] = value() end
    kept[#kept + 1] = list
    local buf = pick(buffers)
    call('lsp', vim.lsp.diagnostic.on_publish_diagnostics, nil, { uri = vim.uri_from_bufnr(buf), diagnostics = list }, { client_id = client, method = 'textDocument/publishDiagnostics' })
    put('went in ' .. text(list))
  end,
  config = function() call('config', D.config, options(), odd(3) and pick(spaces) or nil) end,
  get = function() last_get = call('get', D.get, not odd(4) and some_buffer() or nil, query()) end,
  count = function() call('count', D.count, not odd(4) and some_buffer() or nil, query()) end,
  change = function() change(kept[math.max(1, #kept - rand(3) + 1)]) end,
  change_result = function() change(last_get) end,
  show = function() call('show', D.show, odd(2) and some_space() or nil, odd(2) and pick(buffers) or nil, nil, odd(2) and options() or nil) end,
  show_list = function() call('show list', D.show, pick(spaces), pick(buffers), diagnostics(), options()) end,
  hide = function() call('hide', D.hide, odd(2) and some_space() or nil, odd(2) and some_buffer() or nil) end,
  reset = function() if odd(3) then call('reset', D.reset, odd(2) and some_space() or nil, odd(2) and some_buffer() or nil) end end,
  enable = function() call('enable', D.enable, pick({ true, true, false }), { bufnr = pick(buffers), ns_id = odd(2) and pick(spaces) or nil }) end,
  list = function() call('list', D.toqflist, last_get or {}) end,
  jump = function() call('jump', D.jump, { count = pick({ 1, -1, 2 }), severity = odd(3) and severity_filter() or nil, wrap = pick({ true, false }) }) end,
  float = function()
    local window
    local buf = call('float', function()
      local b, w = D.open_float({ bufnr = pick(buffers), scope = pick({ 'buffer', 'line' }), source = pick({ true, false, 'if_many' }), severity_sort = pick({ true, false }), pos = 0 })
      window = w
      return b and api.nvim_buf_get_lines(b, 0, -1, false)
    end)
    if window and api.nvim_win_is_valid(window) then api.nvim_win_close(window, true) end
  end,
  status = function() call('status', D.status, pick(buffers)) end,
  edit = function()
    local buf = buffers[rand(3)]
    if api.nvim_buf_is_loaded(buf) then
      local last = api.nvim_buf_line_count(buf)
      call('edit', api.nvim_buf_set_lines, buf, math.min(rand(3) - 1, last), math.min(rand(5), last), false, pick({ {}, { 'new' }, { 'two', '둘' } }))
    end
  end,
  priority = function() if odd(2) then vim.hl.priorities.diagnostics = odd(2) and 150 or pick(odd_priority) end end,
  load = function()
    if odd(3) then
      local buf = buffers[4]
      if api.nvim_buf_is_loaded(buf) then vim.cmd('silent! bunload! ' .. buf) else call('load', vim.fn.bufload, buf) end
    end
  end,
  hook = function()
    if not odd(3) then return end
    local handler = D.handlers[shown]
    local old, changes = handler.show, odd(3)
    handler.show = function(ns, buf, list, opts)
      put('handler ' .. text({ ns, buf, list }))
      if changes and type(list[1]) == 'table' then list[1].severity = 3 end
      return old(ns, buf, list, opts)
    end
    steps.set()
    handler.show = old
  end,
}
local often = { 'set', 'set', 'set', 'lsp', 'lsp', 'config', 'config', 'get', 'get', 'count' }
local all = vim.tbl_keys(steps)
table.sort(all)

D.config({ signs = false, underline = false, virtual_text = false, virtual_lines = false, [shown] = true })
for step = 1, 40 do
  local name = odd(2) and pick(often) or pick(all)
  put(('-- %d %s'):format(step, name))
  steps[name]()
  for _, event in ipairs(events) do put(event) end
  events = {}
  vim.wait(0)
  marks()
  for _, buf in ipairs(buffers) do call('all of ' .. buf, D.get, buf) end
  for _, line in ipairs(vim.split(vim.fn.execute('messages'), '\n')) do
    -- Where in which file is another matter.
    if not line:find('^\t') and not line:find('^stack traceback') then put('message ' .. message(line)) end
  end
  vim.cmd('messages clear')
end
put('end')
local file = assert(io.open(vim.env.RESULT, 'w'))
file:write(table.concat(out, '\n'))
file:close()
"""

SEEDS = (1, 120)


def run(binary: Path, seed: int) -> list[str]:
    with TemporaryDirectory(prefix="diagnostic-odd-") as home:
        script, result = Path(home) / "case.lua", Path(home) / "result"
        script.write_text(LUA, encoding="utf-8")
        command = [str(binary), "--clean", "--headless", "-n", "-i", "NONE", "-c", f"luafile {script}", "-c", "qa!"]
        env = editor_env(binary, home, SEED=str(seed), RESULT=str(result))
        try:
            done = subprocess.run(command, env=env, cwd=home, capture_output=True, text=True, errors="replace", timeout=60)
        except subprocess.TimeoutExpired:
            return ["the editor did not end"]
        if not result.exists():
            return [f"exit {done.returncode}: {done.stderr.replace(home, 'HOME')[-1500:]}"]
        return result.read_text(encoding="utf-8").replace(home, "HOME").splitlines()


def differences(binary: Path, seed: int) -> tuple[int, str, str, str] | None:
    """The first difference: the number of the line, the step it is in, and both lines."""
    mine, nvim = run(binary, seed), run(pinned_nvim(), seed)
    if nvim[-1] != "end":
        return 0, "the oracle failed", "", nvim[-1]
    for _ in range(6):
        step = ""
        for number in range(max(len(mine), len(nvim))):
            a, b = (lines[number] if number < len(lines) else "nothing" for lines in (mine, nvim))
            if a != b:
                break
            step = a if a.startswith("-- ") else step
        else:
            return None
        # The order of `pairs()` over names differs between two runs of nvim, so the first of two errors does.
        again = run(pinned_nvim(), seed)
        if again == nvim:
            continue
        nvim = again
        if any(x != y for x, y in zip(nvim[: number + 1], mine)):
            continue
    return number, step, a, b


def main() -> int:
    binary = Path(sys.argv[1]).resolve()
    first, count = (int(a) for a in sys.argv[2:4]) if len(sys.argv) > 3 else SEEDS
    bad = 0
    with ThreadPoolExecutor(3) as pool:
        for seed, found in zip(range(first, first + count), pool.map(lambda s: differences(binary, s), range(first, first + count))):
            if found is None:
                continue
            bad += 1
            if bad <= 12:
                number, step, a, b = found
                at = max(0, next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b))) - 100)
                print(f"seed {seed} line {number} {step}\n  rvim {a[:30]} ..{a[at:at + 260]}\n  nvim {b[:30]} ..{b[at:at + 260]}")
    if bad:
        print(f"FAIL: {bad} of {count} runs differ from nvim")
        return 1
    print(f"PASS: {count} runs of 40 steps equal nvim")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
