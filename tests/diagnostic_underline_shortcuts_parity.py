#!/usr/bin/env python3
"""An underline of a diagnostic is what vim.hl.range() makes of it, and whoever looks on sees it at work (#928, #1060).

nvim reads the line of a diagnostic when it draws it and calls vim.hl.range() for each group. The handler of rvim
read all lines before the loop, so that a metatable of an item that changed the buffer was drawn with the old line,
and it set the extmark itself: a wrapped vim.fn.getregionpos() was not called, and the underline of a character that
is cut off at the end of the line ended one byte late. The native store draws only while every function that
vim.hl.range() calls is the one of the runtime.
"""

import sys

from _same_answers import compare

SCRIPT = r"""
set noswapfile
lua << EOF
local api, fn = vim.api, vim.fn
local out = {}
local function say(...) out[#out + 1] = fn.strtrans(vim.inspect({ ... }, { newline = '', indent = '' })) end
local count = 0
local quiet = { signs = false, virtual_text = false, virtual_lines = false }
local function with(options) return vim.tbl_extend('force', quiet, options or {}) end
local function open(lines)
  local buf = api.nvim_create_buf(true, false)
  api.nvim_buf_set_lines(buf, 0, -1, false, lines)
  return buf
end
local function marks(buf, ns)
  local underline_ns = vim.diagnostic.get_namespace(ns).user_data.underline_ns
  local rows = {}
  for _, mark in ipairs(underline_ns and api.nvim_buf_get_extmarks(buf, underline_ns, 0, -1, { details = true }) or {}) do
    local d = mark[4]
    rows[#rows + 1] = { mark[1], mark[2], mark[3], d.end_row, d.end_col, d.hl_group, d.priority }
  end
  return rows
end
local function draw(name, buf, items, options)
  count = count + 1
  local ns = api.nvim_create_namespace('test' .. count)
  local ok, message = pcall(vim.diagnostic.set, ns, buf, items, with(options))
  say(name, ok, not ok and tostring(message):gsub('^.-:%d+: ', '') or nil, marks(buf, ns))
  -- Again, from what vim.diagnostic has kept.
  ok, message = pcall(vim.diagnostic.show, ns, buf, nil, with(options))
  say(name, 'again', ok, marks(buf, ns))
  vim.diagnostic.reset(ns, buf)
end
local function item(lnum, col, end_lnum, end_col, severity, tags)
  return { lnum = lnum, col = col, end_lnum = end_lnum, end_col = end_col, severity = severity, message = 'm', _tags = tags }
end

-- Every position of lines whose characters are cut off, broken, wide, composed or missing.
local broken = { 'alpha\195', 'alpha\237\149', '\195', '\195\195a', 'a\128b', '\237\149\156', 'a\237\149\156', 'e\204\129x', 'e\204', '', 'a\tb', '\240\159\152', 'a\0b', '\0' }
for _, options in ipairs({ {}, { severity_sort = true } }) do
  for _, line in ipairs(broken) do
    local buf = open({ 'line0', line, 'last' })
    for col = 0, #line + 1 do
      local list = {}
      for end_col = 0, #line + 1 do
        local tags = end_col % 3 == 1 and { unnecessary = true } or end_col % 3 == 2 and { unnecessary = true, deprecated = true } or nil
        draw({ line, col, end_col }, buf, { item(1, col, 1, end_col, end_col % 4 + 1, tags) }, options)
        list[#list + 1] = item(1, col, 1, end_col, end_col % 4 + 1, tags)
      end
      draw({ line, col, 'all' }, buf, list, options)
      draw({ line, col, 'from' }, buf, { item(0, 2, 1, col, 1), item(1, col, 2, 2, 2) }, options)
    end
  end
end

-- The bytes that ++bad=drop leaves behind the text of the last line.
for _, bytes in ipairs({ 'line0\nalpha\195', 'line0\na\237\149\156\240\170\181', 'line0\n\195', 'line0\nabc\226\130\n' }) do
  local file = assert(io.open('in', 'wb'))
  file:write(bytes)
  file:close()
  vim.cmd('silent! edit! ++enc=utf-8 ++bad=drop in')
  local buf, last = api.nvim_get_current_buf(), fn.line('$') - 1
  for col = 0, 9 do
    for end_col = 0, 9 do
      draw({ bytes, col, end_col }, buf, { item(last, col, last, end_col, 1, { unnecessary = true }) })
      draw({ bytes, col, end_col, 'two' }, buf, { item(0, 1, 0, 3, 1), item(last, col, last, end_col, 2) })
    end
  end
end

-- An item that changes the buffer when the handler looks at it.
local changes = {
  delete = function(buf) api.nvim_buf_set_lines(buf, 1, 2, false, {}) end,
  shorten = function(buf) api.nvim_buf_set_lines(buf, 1, 2, false, { 'xyz' }) end,
  lengthen = function(buf) api.nvim_buf_set_lines(buf, 1, 2, false, { ('long'):rep(9) }) end,
  empty = function(buf) api.nvim_buf_set_lines(buf, 0, -1, false, {}) end,
  wide = function(buf) api.nvim_buf_set_lines(buf, 1, 2, false, { ('\237\149\156'):rep(6) }) end,
  first = function(buf) api.nvim_buf_set_lines(buf, 0, 1, false, { 'a', 'b' }) end,
}
for _, name in ipairs({ 'delete', 'shorten', 'lengthen', 'empty', 'wide', 'first' }) do
  for _, key in ipairs({ '_tags', 'unnecessary', 'deprecated' }) do
    for _, col in ipairs({ 0, 1, 10 }) do
      for _, at in ipairs({ 1, 2, 3 }) do
        local buf = open({ 'first line', 'second long line', 'third line' })
        local list = { item(0, 0, 0, 5, 1), item(1, col, 1, 12, 2), item(2, 1, 2, 4, 3) }
        local changed = false
        local meta = { __index = function(_, asked)
          if asked == key and not changed then
            changed = true
            changes[name](buf)
          end
        end }
        if key == '_tags' then
          list[at]._tags = nil
          setmetatable(list[at], meta)
        else
          list[at]._tags = setmetatable({}, meta)
        end
        draw({ name, key, col, at }, buf, list)
        say(changed, api.nvim_buf_get_lines(buf, 0, -1, false))
        pcall(api.nvim_buf_delete, buf, { force = true })
      end
    end
  end
end

-- Who wraps a function that vim.hl.range() calls sees its calls.
local plain = { item(0, 0, 0, 5, 1), item(1, 2, 1, 6, 2, { deprecated = true }), item(1, 3, 1, 4, 4) }
local function wrapped(name, owner, key, value)
  local original = owner[key]
  local calls = {}
  value = value or function(...)
    if debug.traceback():find('vim/hl.lua', 1, true) then
      calls[#calls + 1] = vim.inspect({ ... }, { newline = '', indent = '', process = function(v) return type(v) ~= 'function' and v or nil end })
    end
    return original(...)
  end
  for _, late in ipairs({ false, true }) do
    local buf = open({ 'hello world', 'second line' })
    if not late then owner[key] = value end
    draw({ name, late }, buf, vim.deepcopy(plain), { underline = late and function() owner[key] = value; return true end or true })
    owner[key] = original
    -- The buffers of the two editors have the same numbers.
    say(name, late, calls)
    calls = {}
    draw({ name, 'after' }, buf, vim.deepcopy(plain))
    say(name, 'after', calls)
  end
end
wrapped('getregionpos', fn, 'getregionpos')
wrapped('getregionpos of a user', fn, 'getregionpos', function(from, to) return { { { 0, from[2], 1, 0 }, { 0, to[2], 3, 0 } } } end)
wrapped('col', fn, 'col')
wrapped('col of a user', fn, 'col', function() return 3 end)
wrapped('call', vim, 'call')
wrapped('_with', vim, '_with')
wrapped('_resolve_bufnr', vim, '_resolve_bufnr')
wrapped('nvim_buf_line_count', api, 'nvim_buf_line_count')
wrapped('nvim_buf_set_extmark', api, 'nvim_buf_set_extmark')
wrapped('range', vim.hl, 'range')
wrapped('range of a user', vim.hl, 'range', function() end)
local function_table = vim.fn
wrapped('fn', vim, 'fn', setmetatable({ getregionpos = function(from, to)
  return { { { 0, from[2], 1, 0 }, { 0, to[2], 2, 0 } } }
end }, { __index = function_table }))
-- A function that is asked for again is made again, and is nvim's own.
fn.getregionpos, fn.col = nil, nil
draw('made again', open({ 'hello world', 'second line' }), vim.deepcopy(plain))
vim.g.o = out
EOF
"""

if __name__ == "__main__":
    sys.exit(compare(sys.argv, SCRIPT))
