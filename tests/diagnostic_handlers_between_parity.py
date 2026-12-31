#!/usr/bin/env python3
# mode: positional-binary (binary under test is argv[1])
"""What the handlers of vim.diagnostic get and draw when something else runs in between (#993-#996 #998 #1021-#1023).

nvim 0.12.6 takes the list of diagnostics once for all handlers. Handlers and option functions of the user
change it, change the store, or change the buffer before a built-in handler draws; a table is set in two
buffers; a finalizer uses the store while it makes tables; a list is refused, and no namespace may be
left; a function was wrapped before the modules that use it were loaded; the event after a list was
replaced has the data of nvim. Each case runs in its own process, for several orders of the handlers, and has to print what nvim
prints.

usage: diagnostic_handlers_between_parity.py <binary> [case...]
"""

import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

ORDERS = [
    ("signs,underline,virtual_text,virtual_lines", "first"),
    ("virtual_lines,virtual_text,underline,signs", "last"),
    ("underline,virtual_text,signs,virtual_lines", "first"),
]

SCRIPT = r"""
-- `pairs(vim.diagnostic.handlers)` has another order in each process: here it is that of $ORDER.
do
  local old, rank = pairs, {}
  for i, n in ipairs(vim.split(vim.env.ORDER, ',')) do rank[n] = i end
  local others = vim.env.OTHERS == 'first' and 0 or 100
  function pairs(t)
    if rawequal(t, rawget(vim, 'diagnostic') and vim.diagnostic.handlers) then
      local names = {}
      for k in old(t) do names[#names + 1] = k end
      table.sort(names, function(a, b)
        local x, y = rank[a] or others, rank[b] or others
        if x ~= y then return x < y end
        return a < b
      end)
      local i = 0
      return function() i = i + 1 if names[i] then return names[i], t[names[i]] end end
    end
    return old(t)
  end
end
-- What a user does in init.lua: here nothing of vim.diagnostic, vim.lsp and vim.hl is loaded.
local calls = {}
local early = vim.env.CASES:match('^early_(.*)')
if early then
  local at = early == 'range' and vim.hl or vim.api
  local old = at[early]
  at[early] = old and function(...)
    calls[#calls + 1] = { early, select(early == 'nvim_exec_autocmds' and 1 or 3, ...) }
    return old(...)
  end
end
local api, D = vim.api, vim.diagnostic
local out = {}
local function P(...)
  local t = {}
  for i = 1, select('#', ...) do
    local v = select(i, ...)
    t[i] = type(v) == 'string' and v or vim.inspect(v, { newline = ' ', indent = '' })
  end
  out[#out + 1] = (table.concat(t, ' '):gsub('0x%x+', '0x'):gsub('[^%s\']+%.lua:%d+: ', ''))
end
local function E(name, f, ...)
  local r = { pcall(f, ...) }
  P(name, unpack(r, 1, table.maxn(r)))
  return r[2]
end
local function marks(b, ids)
  for name, ns in vim.spairs(api.nvim_get_namespaces()) do
    if name:find('diagnostic') then
      for _, m in ipairs(api.nvim_buf_get_extmarks(b, ns, 0, -1, { details = true })) do
        m[4].ns_id = nil
        P('mark', b, name, m)
      end
    end
  end
end
local function buf(lines, name)
  local b = api.nvim_create_buf(true, false)
  if name then api.nvim_buf_set_name(b, name) end
  api.nvim_buf_set_lines(b, 0, -1, false, lines or { 'hello world', 'second line', 'third one', 'fourth' })
  return b
end
local function only(o)
  D.config(vim.tbl_extend('force', { signs = false, underline = false, virtual_text = false, virtual_lines = false }, o))
end
local ns = api.nvim_create_namespace('one')
local function lsp(b, list, client)
  vim.lsp.diagnostic.on_publish_diagnostics(nil, { uri = vim.uri_from_bufnr(b), diagnostics = list }, { client_id = client or 1, method = 'textDocument/publishDiagnostics' })
end
local function L(l, c, l2, c2, sev, more)
  return vim.tbl_extend('force', { range = { start = { line = l, character = c }, ['end'] = { line = l2, character = c2 } }, message = 'm' .. l .. c, severity = sev }, more or {})
end
local C = {}

-- the same list in two buffers
function C.shared_list()
  only({ underline = true, signs = true })
  local a, b = buf(), buf({ 'x' })
  local list = { { lnum = 2, col = 5, end_col = 8, message = 'm' } }
  E('a', D.set, ns, a, list)
  marks(a)
  E('b', D.set, ns, b, list)
  E('show a', D.show, ns, a)
  marks(a) marks(b)
end
function C.shared_list_ok()
  only({ underline = true })
  local a, b = buf(), buf({ 'x', 'y', 'zz' })
  local list = { { lnum = 2, col = 5, end_col = 8, message = 'm' } }
  E('a', D.set, ns, a, list)
  E('b', D.set, ns, b, list)
  E('show a', D.show, ns, a)
  marks(a) marks(b)
end
function C.bufnr_changed()
  only({ underline = true })
  local a, b = buf(), buf({ 'x', 'y', 'zz' })
  local list = { { lnum = 2, col = 5, end_col = 8, message = 'm' } }
  E('a', D.set, ns, a, list)
  list[1].bufnr = b
  E('show a', D.show, ns, a) marks(a)
  list[1].bufnr = nil
  E('show a', D.show, ns, a) marks(a)
  list[1].bufnr = 77
  E('show a', D.show, ns, a) marks(a)
end
-- a handler that runs before another one changes what it gets
local function first_handler(change)
  only({ signs = true, underline = true, virtual_text = true })
  for _, name in ipairs({ 'aa', 'b', 'my/handler', 'zz', 'notify', 'foo', 'x1', 'x2', 'x3' }) do
    D.handlers[name] = { show = function(n, b, l, o) change(n, b, l, o, name) end }
  end
  local order = {}
  for k in pairs(D.handlers) do order[#order + 1] = k end
  P('order', order)
end
function C.handler_changes()
  first_handler(function(_, _, l) l[1].severity = 3 l[1].col = 2 end)
  D.config({ x1 = true, x2 = true, x3 = true, foo = true, aa = true, zz = true, b = true, notify = true })
  local b = buf()
  E('set', D.set, ns, b, { { lnum = 0, col = 0, end_col = 5, message = 'm' }, { lnum = 1, col = 0, end_col = 5, message = 'n' } })
  marks(b)
end
for _, wrapped in ipairs({ 'signs', 'underline', 'virtual_text', 'virtual_lines' }) do
  C['wrapped_' .. wrapped] = function()
    only({ signs = true, underline = true, virtual_text = true, virtual_lines = true })
    local old = D.handlers[wrapped].show
    D.handlers[wrapped].show = function(n, b, l, o)
      for _, d in ipairs(l) do d.severity = 4 end
      table.remove(l)
      return old(n, b, l, o)
    end
    local b = buf()
    E('set', D.set, ns, b, { { lnum = 0, col = 0, end_col = 5, message = 'm' }, { lnum = 1, col = 0, end_col = 5, message = 'n' } })
    marks(b)
    lsp(b, { L(0, 1, 0, 4, 1), L(1, 1, 1, 4, 2) })
    marks(b)
    P(D.count(b), D.get(b))
  end
  C['wrapped_set_' .. wrapped] = function()
    only({ signs = true, underline = true, virtual_text = true, virtual_lines = true })
    local old = D.handlers[wrapped].show
    local once
    D.handlers[wrapped].show = function(n, b, l, o)
      if not once then
        once = true
        D.set(n, b, { { lnum = 2, col = 1, end_col = 3, message = 'inner', severity = 2 } })
      end
      return old(n, b, l, o)
    end
    local b = buf()
    E('set', D.set, ns, b, { { lnum = 0, col = 0, end_col = 5, message = 'm' }, { lnum = 1, col = 0, end_col = 5, message = 'n' } })
    marks(b)
    once = false
    lsp(b, { L(0, 1, 0, 4, 1), L(1, 1, 1, 4, 2) })
    marks(b)
    P(D.count(b), D.get(b))
  end
end
-- 30 handlers of the user: one of them is before the built-in ones in the order of pairs()
local function many(change)
  only({ signs = true, underline = true })
  local done
  local o = {}
  for i = 1, 40 do
    D.handlers['user' .. i] = { show = function(n, b, l, oo) if not done then done = true change(n, b, l, oo) end end }
    o['user' .. i] = true
  end
  D.config(o)
  return function() done = false end
end
function C.user_handler_changes()
  local again = many(function(_, _, l) l[1].severity = 3 l[2].col = 2 end)
  local b = buf()
  E('set', D.set, ns, b, { { lnum = 0, col = 0, end_col = 5, message = 'm' }, { lnum = 1, col = 0, end_col = 5, message = 'n' } }) marks(b)
  again()
  lsp(b, { L(0, 1, 0, 4, 1), L(1, 1, 1, 4, 2) }) marks(b)
end
function C.user_handler_removes()
  local again = many(function(_, _, l) table.remove(l) end)
  local b = buf()
  E('set', D.set, ns, b, { { lnum = 0, col = 0, end_col = 5, message = 'm' }, { lnum = 1, col = 0, end_col = 5, message = 'n' } }) marks(b)
  again()
  lsp(b, { L(0, 1, 0, 4, 1), L(1, 1, 1, 4, 2) }) marks(b)
end
function C.user_handler_sets()
  local again = many(function(n, b, l) D.set(n, b, { { lnum = 2, col = 1, end_col = 3, message = 'inner', severity = 2 } }) end)
  local b = buf()
  E('set', D.set, ns, b, { { lnum = 0, col = 0, end_col = 5, message = 'm' }, { lnum = 1, col = 0, end_col = 5, message = 'n' } }) marks(b)
  again()
  lsp(b, { L(0, 1, 0, 4, 1), L(1, 1, 1, 4, 2) }) marks(b)
end
function C.user_handler_resets()
  local again = many(function(n, b, l) D.reset(n, b) end)
  local b = buf()
  E('set', D.set, ns, b, { { lnum = 0, col = 0, end_col = 5, message = 'm' }, { lnum = 1, col = 0, end_col = 5, message = 'n' } }) marks(b)
  again()
  lsp(b, { L(0, 1, 0, 4, 1), L(1, 1, 1, 4, 2) }) marks(b)
end
function C.user_handler_edits()
  local again = many(function(n, b, l) api.nvim_buf_set_lines(b, 0, -1, false, { 'x', 'y' }) end)
  local b = buf()
  E('set', D.set, ns, b, { { lnum = 0, col = 0, end_col = 5, message = 'm' }, { lnum = 3, col = 0, end_col = 5, message = 'n' } }) marks(b)
  again() api.nvim_buf_set_lines(b, 0, -1, false, { 'hello world', 'hello', 'more here', 'and' })
  E('lsp', lsp, b, { L(0, 1, 0, 4, 1), L(3, 1, 3, 2, 2) }) marks(b)
end
function C.user_handler_priority()
  many(function(n, b, l, o) o.signs.text = { 'ZZ' } o.signs.priority = 50 o.underline.severity = 2 o.severity_sort = true end)
  local b = buf()
  E('set', D.set, ns, b, { { lnum = 0, col = 0, end_col = 5, message = 'm' }, { lnum = 3, col = 0, end_col = 4, message = 'n' } }) marks(b)
end
-- an option function that changes the list
function C.option_function_sets()
  local b = buf()
  local done
  only({ underline = function(n, bb)
    if not done then done = true D.set(n, bb, { { lnum = 2, col = 1, end_col = 3, message = 'inner', severity = 2 } }) end
    return true
  end })
  E('set', D.set, ns, b, { { lnum = 0, col = 0, end_col = 5, message = 'm' } })
  marks(b)
  P(D.get(b))
end
function C.option_function_resets()
  local b = buf()
  only({ signs = function(n, bb) D.reset(n, bb) return true end })
  E('set', D.set, ns, b, { { lnum = 0, col = 0, end_col = 5, message = 'm' } })
  marks(b)
  P(D.get(b))
end
-- tags with a metatable
function C.tags_meta()
  only({ underline = true })
  local b = buf()
  E('set', D.set, ns, b, { { lnum = 0, col = 0, end_col = 5, message = 'm', _tags = setmetatable({}, { __index = { deprecated = true } }) } })
  marks(b)
end
-- stale lines beyond the buffer
function C.lsp_beyond_sort()
  for _, sort in ipairs({ true, { reverse = true } }) do
    only({ underline = true, signs = true, severity_sort = sort })
    local b = buf(nil, '/lsp_beyond' .. type(sort))
    lsp(b, { L(1000, 5, 1000, 5, 1), L(2000, 1, 2000, 1, 1), L(1, 2, 1, 4, 1), L(50, 0, 50, 2, 1, { tags = { 1 } }) })
    marks(b)
    api.nvim_buf_set_lines(b, -1, -1, false, { 'more', 'and' })
    D.show()
    marks(b)
  end
end
function C.lsp_delete_then_show()
  for i, sort in ipairs({ false, true, { reverse = true } }) do
    only({ underline = true, signs = { text = { 'A', 'B', 'C', 'D' } }, severity_sort = sort })
    local b = buf({ 'aaaaaaaaaa', 'bbbbbbbbbb', 'cccccccccc', 'dddddddddd', 'eeeeeeeeee' }, '/lsp_delete' .. i)
    lsp(b, { L(4, 1, 4, 8, 1), L(3, 5, 3, 9, 1), L(2, 7, 2, 9, 1, { tags = { 1 } }), L(0, 2, 0, 4, 1), L(4, 1, 4, 8, 2) })
    api.nvim_buf_set_lines(b, 1, -1, false, {})
    E('show', D.show, nil, b)
    marks(b)
  end
end
-- names of highlight groups made by the first use
function C.hl_order()
  only({ signs = { numhl = { 'NewA', 'NewB', 'NewC', 'NewD' }, linehl = { 'LineA', 'LineB', 'LineC', 'LineD' } } })
  local b = buf()
  D.set(ns, b, { { lnum = 0, message = 'm', severity = 4 }, { lnum = 1, message = 'm', severity = 1 } })
  -- Which of the options of one extmark is first depends on the hashes of their names.
  P(vim.fn.hlID('NewA') > vim.fn.hlID('NewD'), vim.fn.hlID('LineA') > vim.fn.hlID('LineD'), vim.fn.hlID('NewB'))
end
-- namespaces that are made
local function namespaces()
  local list = {}
  for name, id in vim.spairs(api.nvim_get_namespaces()) do list[#list + 1] = name .. '=' .. id - ns end
  P(list)
  P(D.get_namespaces())
end
function C.ns_after_signs() only({ signs = true }) D.set(ns, buf(), { { lnum = 0, message = 'm' } }) namespaces() end
function C.ns_after_underline() only({ underline = true }) D.set(ns, buf(), { { lnum = 0, col = 1, end_col = 3, message = 'm' } }) namespaces() end
function C.ns_after_both() D.set(ns, buf(), { { lnum = 0, col = 1, end_col = 3, message = 'm' } }) namespaces() end
function C.ns_after_error() E('set', D.set, ns, buf(), { { col = 1 } }) namespaces() end
function C.ns_after_lsp_error() E('lsp', lsp, buf(nil, '/x1'), { L('a', 1, 1, 1) }) namespaces() end
function C.ns_after_lsp() only({ signs = true }) lsp(buf(nil, '/x1'), { L(0, 1, 1, 1) }) namespaces() end
function C.ns_signs_error() only({ signs = { priority = 'bad' } }) E('set', D.set, ns, buf(), { { lnum = 0, message = 'm' } }) namespaces() end
function C.finalizer()
  -- a finalizer that uses vim.diagnostic while the store makes tables
  only({ signs = true })
  local b = buf(nil, '/fin')
  local n, fails = 0, {}
  local list = {}
  for i = 1, 3000 do list[i] = L(i % 4, 1, i % 4, 3, i % 4 + 1, { code = i }) end
  local function mk()
    local p = newproxy(true)
    getmetatable(p).__gc = function()
      n = n + 1
      local ok, err = pcall(D.set, ns, b, { { lnum = 0, message = 'gc' } })
      if not ok then fails[tostring(err)] = true end
      ok, err = pcall(D.count, b)
      if not ok then fails[tostring(err)] = true end
    end
  end
  for round = 1, 40 do
    for _ = 1, 20 do mk() end
    lsp(b, list)
    D.count(b)
    D.get(b)
  end
  P(n > 0, fails)
end
-- Finalizers run all the time; when `job.go` is set, the one after `job.skip` others calls it once.
local function finalizers(job)
  local function mk()
    getmetatable(newproxy(true)).__gc = function()
      local go = job.go
      if go and job.skip > 0 then
        job.skip = job.skip - 1
      elseif go then
        job.go, job.n = nil, (job.n or 0) + 1
        go()
      end
      if not job.stop then mk() end
    end
  end
  for _ = 1, 20 do mk() end
  collectgarbage('setpause', 1)
end
function C.finalizer_resets()
  -- the other namespaces are reset while a query makes tables (#1023)
  only({})
  local b, job = buf(nil, '/fin'), {}
  local list, others = {}, {}
  for i = 1, 40 do list[i] = L(i % 4, 1, i % 4, 3, i % 4 + 1, { code = i }) end
  for i = 1, 8 do others[i] = api.nvim_create_namespace('other' .. i) end
  finalizers(job)
  for i = 1, 200 do
    for _, x in ipairs(others) do D.set(x, b, { { lnum = 0, message = 'm' } }) end
    lsp(b, list)
    job.skip, job.go = i % 20, function() for _, x in ipairs(others) do D.reset(x, b) end end
    if i % 2 == 0 then D.get(b) else D.get() end
    job.go = nil
  end
  job.stop = true
  collectgarbage('setpause', 200)
  P(job.n > 0)
end
function C.finalizer_replaces()
  -- the list that set() or get() is at work with is replaced: what is drawn is what get() has
  only({ signs = true })
  local b, lns, job, wrong = buf(nil, '/fin'), vim.lsp.diagnostic.get_namespace(1), {}, 0
  local function some(n)
    local t, l = {}, {}
    for i = 1, n do t[i], l[i] = { lnum = 0, message = 's' .. i }, L(0, 1, 0, 3, 1) end
    return t, l
  end
  finalizers(job)
  for i = 1, 3000 do
    local t, l = some(3)
    local t2, l2 = some(5)
    if i % 3 == 0 then lsp(b, l) end
    job.skip = i % 40
    job.go = function() if i % 2 == 0 then D.set(lns, b, t2) else lsp(b, l2) end end
    if i % 3 == 0 then D.get(b) elseif i % 3 == 1 then D.set(lns, b, t) else lsp(b, l) end
    job.go = nil
    D.show(lns, b)
    if #api.nvim_buf_get_extmarks(b, D.get_namespace(lns).user_data.sign_ns, 0, -1, {}) ~= #D.get(b) then
      wrong = wrong + 1
    end
  end
  job.stop = true
  collectgarbage('setpause', 200)
  P(job.n > 0, wrong)
end
-- Compiled code runs finalizers wherever it goes back to the interpreter: here nearly every path is compiled at once.
function C.finalizer_replaces_compiled()
  require('jit.opt').start('hotloop=1', 'hotexit=1')
  C.finalizer_replaces()
end
function C.finalizer_mixes()
  -- also with lists that become empty and with reset()
  require('jit.opt').start('hotloop=1', 'hotexit=1')
  only({ signs = true })
  local b, lns, job, wrong = buf(nil, '/fin'), vim.lsp.diagnostic.get_namespace(1), {}, {}
  local function change(kind, n)
    local t, l = {}, {}
    for i = 1, n do t[i], l[i] = { lnum = 0, message = 's' .. i }, L(0, 1, 0, 3, 1) end
    return function()
      if kind == 0 then D.set(lns, b, t) elseif kind == 1 then lsp(b, l) elseif kind == 2 then D.set(lns, b, {}) else D.reset(lns, b) end
    end
  end
  D.set(ns, b, { { lnum = 0, message = 'other' } })
  finalizers(job)
  for i = 1, 4000 do
    local outer, inner = change(i % 4, 3), change(math.floor(i / 4) % 4, 5)
    job.skip, job.go = i % 37, inner
    outer()
    if i % 5 == 0 then D.get(b) end
    job.go = nil
    D.show(lns, b)
    local list, marks = D.get(b, { namespace = lns }), api.nvim_buf_get_extmarks(b, D.get_namespace(lns).user_data.sign_ns, 0, -1, {})
    local count = 0
    for _, n in pairs(D.count(b, { namespace = lns })) do count = count + n end
    if #marks ~= #list or count ~= #list or #D.get(b, { namespace = ns }) ~= 1 then
      local kind = i % 4 .. '/' .. math.floor(i / 4) % 4
      wrong[kind] = (wrong[kind] or 0) + 1
    end
  end
  job.stop = true
  collectgarbage('setpause', 200)
  P(job.n > 0, wrong)
end
function C.replaced_api()
  only({ signs = true, underline = true })
  local b = buf()
  local set, n = api.nvim_buf_set_extmark, 0
  api.nvim_buf_set_extmark = function(...) n = n + 1 P('set_extmark', ...) return set(...) end
  D.set(ns, b, { { lnum = 0, col = 1, end_col = 3, message = 'm' } })
  lsp(b, { L(0, 1, 0, 3, 2) })
  api.nvim_buf_set_extmark = set
  local ex = api.nvim_exec_autocmds
  api.nvim_exec_autocmds = function(...) P('exec', ...) return ex(...) end
  D.set(ns, b, { { lnum = 0, col = 1, end_col = 3, message = 'm' } })
  D.reset(ns, b)
  api.nvim_exec_autocmds = ex
  local cl = api.nvim_buf_clear_namespace
  api.nvim_buf_clear_namespace = function(...) P('clear', ...) return cl(...) end
  D.set(ns, b, { { lnum = 0, col = 1, end_col = 3, message = 'm' } })
  api.nvim_buf_clear_namespace = cl
end
for _, name in ipairs({
  'nvim_buf_set_extmark',
  'nvim_buf_get_lines',
  'nvim_buf_clear_namespace',
  'nvim_exec_autocmds',
  'range',
}) do
  C['early_' .. name] = function()
    only({ signs = true, underline = true })
    local b = buf(nil, '/early')
    api.nvim_create_autocmd('DiagnosticChanged', { callback = function(ev) P('ev', ev.data) end })
    D.set(ns, b, { { lnum = 0, col = 1, end_col = 3, message = 's' } })
    lsp(b, { L(1, 1, 1, 3, 2) })
    P(#calls > 0, calls)
    marks(b)
  end
end
for _, when in ipairs({ 'before', 'after' }) do
  C['wrapped_set_' .. when .. '_lsp'] = function()
    if when == 'after' then P(type(vim.lsp.diagnostic.on_publish_diagnostics)) end
    local old = D.set
    D.set = function(n, b, l, o)
      P('set', l)
      return old(n, b, vim.tbl_filter(function(d) return d.severity == 1 end, l), o)
    end
    local b = buf(nil, '/wrapped')
    lsp(b, { L(0, 1, 0, 3, 1), L(1, 1, 1, 3, 2) })
    P(D.get(b))
    marks(b)
  end
end
-- the event of a list that a handler has replaced
for what, change in pairs({
  set = function(n, b) D.set(n, b, { { lnum = 2, col = 1, end_col = 3, message = 'inner', severity = 2 } }) end,
  lsp = function(_, b) lsp(b, { L(2, 1, 2, 3, 4) }) end,
  other_namespace = function(_, b) D.set(ns, b, { { lnum = 3, message = 'other' } }) lsp(b, { L(2, 1, 2, 3, 4) }, 2) end,
  other_buffer = function() lsp(buf(nil, '/other'), { L(2, 1, 2, 3, 4) }) end,
  reset = function(n, b) D.reset(n, b) end,
  reset_all = function() D.reset() end,
  empty = function(n, b) D.set(n, b, {}) end,
  edit = function(_, _, l) l[1].message = 'edited' table.remove(l) end,
  get = function(_, b) D.get(b)[1].message = 'not seen' end,
  wipe = function(_, b) vim.schedule(function() api.nvim_buf_delete(b, { force = true }) end) end,
}) do
  for _, with in ipairs({ 'handler', 'option' }) do
    C['event_' .. with .. '_' .. what] = function()
      local done = false
      local function once(...)
        if done then return end
        done = true
        change(...)
      end
      if with == 'handler' then
        only({ virtual_text = true, signs = true })
        local old = D.handlers.virtual_text.show
        D.handlers.virtual_text.show = function(n, b, l, o) once(n, b, l) return old(n, b, l, o) end
      else
        only({ virtual_text = function(n, b) once(n, b, { {}, {} }) return true end })
      end
      for i = 1, 2 do
        api.nvim_create_autocmd('DiagnosticChanged', { callback = function(ev)
          P('ev' .. i, ev.data)
          if ev.data.diagnostics[1] then ev.data.diagnostics[1].message = 'of the listener' end
        end })
      end
      local b = buf(nil, '/event')
      E('set', D.set, ns, b, { { lnum = 0, col = 0, end_col = 5, message = 'outer' }, { lnum = 1, message = 'outer2' } })
      done = false
      E('lsp', lsp, b, { L(0, 1, 0, 4, 1), L(1, 1, 1, 4, 2) })
      done = false
      E('empty', lsp, b, {})
      P(D.get(b), D.count(b))
      marks(b)
    end
  end
end
-- what the underline handler raises, and what it has drawn before
function C.underline_odd()
  only({ underline = true })
  local b = buf()
  local function item(more)
    return vim.tbl_extend('force', { lnum = 0, end_lnum = 0, col = 1, end_col = 2, severity = 1, bufnr = b, namespace = ns }, more)
  end
  for _, odd in ipairs({
    item({ lnum = 0.5 }), item({ lnum = 0 / 0 }), item({ lnum = '1' }), item({ lnum = -1 }), item({ lnum = 9 }),
    item({ col = 0.5 }), item({ end_col = 2.5 }), item({ end_col = '3' }), item({ bufnr = 99 }), item({ severity = 7 }),
    { bufnr = b, severity = 1 }, { bufnr = b, severity = 1, lnum = 0 }, { bufnr = b, severity = 1, lnum = 0, col = 1 }, 5, 'x',
  }) do
    E(vim.inspect(odd, { newline = ' ', indent = '' }), D.show, ns, b, { item({ lnum = 2, end_lnum = 2 }), odd, item({ lnum = 3, end_lnum = 3 }) })
    marks(b)
    D.hide(ns, b)
  end
end
function C.two_errors()
  local b = buf()
  E('count', D.count, b, { namespace = true, severity = 'BAD' })
  E('get', D.get, b, { namespace = true, severity = 'BAD' })
end
-- What goes over all namespaces or buffers meets a change in the middle of it (#1021).
local walks = {
  show = function() D.show() end,
  show_buf = function(_, b) D.show(nil, b[2]) end,
  show_ns = function(n) D.show(n[2]) end,
  hide = function() D.hide() end,
  hide_buf = function(_, b) D.hide(nil, b[2]) end,
  reset = function() D.reset() end,
  reset_buf = function(_, b) D.reset(nil, b[2]) end,
  reset_ns = function(n) D.reset(n[2]) end,
  config = function() D.config({ virtual_text = true }) end,
  config_ns = function(n) D.config({ virtual_text = true }, n[2]) end,
  enable = function() D.enable(true) end,
  enable_buf = function(_, b) D.enable(true, { bufnr = b[2] }) end,
  enable_ns = function(n) D.enable(true, { ns_id = n[2] }) end,
  disable = function() D.enable(false) end,
}
local changes = {
  reset_all = function() D.reset() end,
  reset_namespaces = function(n, b, ns_now) for _, x in ipairs(n) do if x ~= ns_now then D.reset(x, b[2]) end end end,
  reset_buffers = function(_, b, _, buf_now) for _, x in ipairs(b) do if x ~= buf_now then D.reset(nil, x) end end end,
  reset_this = function(_, _, ns_now, buf_now) D.reset(ns_now, buf_now) end,
  wipe_others = function(_, b, _, buf_now)
    for _, x in ipairs(b) do
      if x ~= buf_now and api.nvim_buf_is_valid(x) then api.nvim_buf_delete(x, { force = true }) end
    end
  end,
  set_again = function(n, b) for _, x in ipairs(n) do D.set(x, b[2], { { lnum = 1, message = 'again' } }) end end,
  set_more = function(n, b)
    D.set(n[4], b[2], { { lnum = 1, message = 'more' } })
    D.set(n[1], b[4], { { lnum = 1, message = 'more' } })
  end,
}
for walk, go in pairs(walks) do
  C['walk_' .. walk] = function()
    for name, change in vim.spairs(changes) do
      for _, where in ipairs({ 'show', 'hide', 'event' }) do
        only({ h = true })
        D.handlers.h = {}
        local n, b = {}, {}
        for i = 1, 4 do
          n[i] = api.nvim_create_namespace(('walk%d'):format(i))
          b[i] = api.nvim_create_buf(true, false)
          api.nvim_buf_set_lines(b[i], 0, -1, false, { 'one', 'two' })
        end
        for i = 1, 3 do for j = 1, 3 do D.set(n[i], b[j], { { lnum = 0, message = i .. ' ' .. j } }) end end
        local seen, done = {}, false
        local function at(what)
          return function(ns_now, buf_now)
            seen[#seen + 1] = ('%s%d,%d'):format(what:sub(1, 1), ns_now - n[1], buf_now - b[1])
            if what == where and not done then
              done = true
              change(n, b, ns_now, buf_now)
            end
          end
        end
        D.handlers.h = { show = at('show'), hide = at('hide') }
        local event = at('event')
        local id = api.nvim_create_autocmd('DiagnosticChanged', { callback = function(args) event(n[1], args.buf) end })
        E(walk .. ' ' .. name .. ' ' .. where, go, n, b)
        api.nvim_del_autocmd(id)
        D.handlers.h = {}
        P(seen, #D.get(), D.count())
        D.enable(true)
        D.reset()
        for i = 1, 4 do
          if api.nvim_buf_is_valid(b[i]) then api.nvim_buf_delete(b[i], { force = true }) end
        end
      end
    end
  end
end
for _, encoding in ipairs({ 'utf-8', 'utf-16', 'utf-32' }) do
  C['negative_' .. encoding] = function()
    only({ signs = true, underline = true })
    local b = buf({ 'hello world', 'hé 😀 llo' }, '/negative')
    local id = vim.lsp.start({
      name = 's',
      cmd = function()
        return {
          request = function(m, _, cb)
            cb(nil, m == 'initialize' and { capabilities = { positionEncoding = encoding } } or nil)
            return true, 1
          end,
          notify = function() return true end,
          is_closing = function() return false end,
          terminate = function() end,
        }
      end,
    }, { attach = false })
    E('lsp', lsp, b, { L(1, -1, 1, 3, 1), L(0, 2, 0, -5, 2), L(1, 4, 1, 99, 3), L(0, -3, 1, -3, 4) }, id)
    P(D.get(b))
    marks(b)
    -- An empty line, and lines behind the end of the buffer (#1022).
    local b2 = buf({ 'one', '', 'three' }, '/negative_empty')
    E('lsp', lsp, b2, { L(1, -1, 1, -3, 1), L(7, -1, 8, -2, 2), L(0, -1, 1, -1, 3), L(0, -1, 0, 9, 1) }, id)
    P(D.get(b2))
    marks(b2)
  end
end

for _, name in ipairs(vim.split(vim.env.CASES, ' ')) do
  if name == 'list' then
    io.stdout:write(table.concat(vim.tbl_keys(C), ' '))
    return
  end
  local ok, err = xpcall(C[name], debug.traceback)
  if not ok then P('CASE FAILED', err) end
end
io.stdout:write(table.concat(out, '\n') .. '\n')
"""


def run(binary, script, case, order, others):
    with tempfile.TemporaryDirectory(prefix="diag-between-") as home:
        env = editor_env(binary, home, CASES=case, ORDER=order, OTHERS=others)
        done = subprocess.run(
            [binary, "--clean", "--headless", "-n", "-i", "NONE", "-c", f"luafile {script}", "-c", "qa!"],
            env=env, cwd=home, capture_output=True, text=True, errors="replace", timeout=120, stdin=subprocess.DEVNULL,
        )
    end = "" if done.returncode == 0 else f"exit {done.returncode}"
    return (done.stdout + end + done.stderr[-800:]).splitlines()


def main():
    binary, nvim = str(Path(sys.argv[1]).resolve()), str(pinned_nvim())
    with tempfile.TemporaryDirectory(prefix="diag-between-") as folder:
        script = Path(folder) / "cases.lua"
        script.write_text(SCRIPT)
        cases = sys.argv[2:] or sorted(run(nvim, script, "list", *ORDERS[0])[0].split())
        jobs = [(case, *order) for case in cases for order in ORDERS]
        with ThreadPoolExecutor(3) as pool:
            wanted = pool.map(lambda job: run(nvim, script, *job), jobs)
            got = pool.map(lambda job: run(binary, script, *job), jobs)
            results = list(zip(jobs, wanted, got))
    wrong = 0
    for job, want, have in results:
        if want == have and not any("CASE FAILED" in line for line in want):
            continue
        wrong += 1
        at = next((i for i, (a, b) in enumerate(zip(want, have)) if a != b), min(len(want), len(have)))
        print(*job, "line", at)
        for name, lines in (("nvim", want), ("rvim", have)):
            print("  ", name, (lines[at] if at < len(lines) else "<nothing>")[:700])
    if wrong:
        sys.exit(f"FAIL: {wrong} of {len(jobs)} runs differ from nvim")
    print(f"PASS: {len(jobs)} runs of {len(cases)} cases equal nvim")


if __name__ == "__main__":
    main()
