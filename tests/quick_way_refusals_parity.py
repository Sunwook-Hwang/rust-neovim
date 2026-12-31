#!/usr/bin/env python3
# mode: positional-binary (binary under test is argv[1])
"""What nvim 0.12.6 refuses, the quick ways in Rust refuse too, with the same text.

rvim does some work of nvim's Lua modules in Rust: it draws diagnostics, semantic tokens and tree-sitter
highlights, and finds injections. A value that nvim's API gives an error for must not be repaired there in
silence. The rows are the values that went wrong (#912 to #918), and their neighbours at the limits. The
rows with names look at the bytes of a text in an error, which may be no UTF-8 or hold a NUL.

usage: quick_way_refusals_parity.py <binary>
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

from _editor_env import editor_env, pinned_nvim

LUA = r"""
local api, D = vim.api, vim.diagnostic
local out = {}
local function put(name, value)
  local text = type(value) == 'string' and value or vim.inspect(value)
  text = text:gsub('0x%x+', '0x'):gsub('[^\32-\126]', function(c) return ('\\%03d'):format(c:byte()) end)
  -- Where in which file is another matter.
  out[#out + 1] = name .. ': ' .. text:gsub('[%w%p]*/[%w%p]*:%d+: ', ''):gsub('%[string "[^"]*"%]:%d+: ', '')
end
local function try(name, f, ...) put(name, { pcall(f, ...) }) end
local function messages(name)
  for _, line in ipairs(vim.split(vim.fn.execute('messages'), '\n')) do
    if line ~= '' and not line:find('^\t') and not line:find('^stack traceback') then put(name .. ' message', line) end
  end
  vim.cmd('messages clear')
end
local function buffer(lines)
  local buf = api.nvim_create_buf(true, false)
  api.nvim_buf_set_lines(buf, 0, -1, false, lines)
  api.nvim_win_set_buf(0, buf)
  return buf
end
local function marks(name, buf)
  for ns_name, ns in vim.spairs(api.nvim_get_namespaces()) do
    for _, mark in ipairs(api.nvim_buf_get_extmarks(buf, ns, 0, -1, { details = true })) do
      mark[4].ns_id = nil
      put(name .. ' mark ' .. ns_name, { mark[2], mark[3], mark[4] })
    end
  end
end

-- Diagnostics: options of the handlers.
D.config({ signs = false, underline = false, virtual_text = false })
local odd = { 70000, 65536, 65535, 65534, 65533, 0, -1, -5, 10.5, 0 / 0, 1 / 0, 2 ^ 31, 2 ^ 32 + 5, '7', 'bad', true, {} }
local function shown(name, config)
  local buf, ns = buffer({ 'hello world', 'second' }), api.nvim_create_namespace(name)
  try(name, D.set, ns, buf, {
    { lnum = 0, col = 0, end_col = 5, severity = 1, message = 'one' },
    { lnum = 1, col = 1, end_col = 3, severity = 2, message = 'two', _tags = { unnecessary = true } },
  }, config)
  marks(name, buf)
end
for i, value in ipairs(odd) do
  shown('sign priority ' .. i, { signs = { priority = value } })
  shown('sorted sign priority ' .. i, { signs = { priority = value }, severity_sort = true })
  local before = vim.hl.priorities.diagnostics
  vim.hl.priorities.diagnostics = value
  shown('underline priority ' .. i, { underline = true })
  vim.hl.priorities.diagnostics = before
end
for i, value in ipairs({ 123, '', 'abc', 'a', '\255', 'a\0', '한', true, {}, 'A B', ('x'):rep(201), 'a.b@c-d_e', '한글' }) do
  for _, field in ipairs({ 'text', 'numhl', 'linehl' }) do
    -- nvim itself aborts for a sign text that long.
    if field ~= 'text' or type(value) ~= 'string' or #value < 17 then
      shown(('%s %d'):format(field, i), { signs = { [field] = { [1] = value } } })
      shown(('unused %s %d'):format(field, i), { signs = { [field] = { [3] = value } } })
    end
  end
end

-- Diagnostics of a language server: each table in them is copied, wherever it is.
local function publish(buf, diagnostics)
  vim.lsp.diagnostic.on_publish_diagnostics(nil, { uri = vim.uri_from_bufnr(buf), diagnostics = diagnostics }, { client_id = 1, method = 'textDocument/publishDiagnostics' })
end
local function item(data)
  return { range = { start = { line = 0, character = 0 }, ['end'] = { line = 0, character = 5 } }, severity = 1, message = 'm', data = data }
end
local function named_buffer(name)
  local buf = buffer({ 'hello world' })
  api.nvim_buf_set_name(buf, vim.fn.getcwd() .. '/' .. name)
  return buf
end
for depth = 0, 8 do
  local buf, shared = named_buffer('copies' .. depth), { x = 1 }
  local data = { a = shared, b = shared }
  for _ = 1, depth do data = { inner = data } end
  publish(buf, { item(data) })
  local function leaf()
    local found = D.get(buf, { lnum = 0 })[1].user_data.lsp.data
    for _ = 1, depth do found = found.inner end
    return found
  end
  local first = leaf()
  first.a.x = 777
  put('copies ' .. depth, { first.a == first.b, first.b.x, leaf().a.x, leaf().b.x, shared.x })
end

-- A coroutine is another lua_State, not another store.
local other, here = named_buffer('other'), named_buffer('here')
publish(other, { item() })
coroutine.wrap(function() D.set(api.nvim_create_namespace('coroutine'), here, { { lnum = 0, col = 0, message = 'x' } }) end)()
put('coroutine', { #D.get(other), #D.get(here), D.count(), D.count(other) })

-- What the event cannot carry.
local event_data
api.nvim_create_autocmd('DiagnosticChanged', { callback = function(event) event_data = event.data.diagnostics[1] end })
for name, value in vim.spairs({ thread = coroutine.create(function() end), func = print, mixed = { 1, x = 2 }, nested = { { { y = print } } }, nul = { ['a\0b'] = 1 }, zero = -0.0, empty = { a = {}, b = vim.empty_dict() } }) do
  local buf = named_buffer('event' .. name)
  try('event ' .. name, publish, buf, { item(value) })
  try('event of set ' .. name, D.set, api.nvim_create_namespace('event'), buf, { { lnum = 0, col = 0, message = 'x', user_data = value } })
  try('event get ' .. name, function() return #D.get(buf) end)
  put('event got ' .. name, event_data)
end
vim.cmd('messages clear')

-- Semantic tokens.
local tokens_ran
local function tokens(name, priority)
  local buf = named_buffer(name:gsub('[^%w]', '_') .. '.x')
  tokens_ran = false
  local before = vim.hl.priorities.semantic_tokens
  vim.hl.priorities.semantic_tokens = priority
  local id = vim.lsp.start({
    name = name,
    cmd = function()
      local id = 0
      local function request(method, _, reply, sent)
        id = id + 1
        local this = id
        local result ---@type any
        if method == 'initialize' then
          local legend = { tokenTypes = { 'variable' }, tokenModifiers = { 'readonly', 'static' } }
          result = { capabilities = { semanticTokensProvider = { legend = legend, full = true } } }
        elseif method == 'textDocument/semanticTokens/full' then
          result = { data = { 0, 0, 5, 0, 1, 0, 6, 5, 0, 0 } }
        end
        vim.schedule(function()
          if sent then sent(this) end
          reply(nil, result, this)
          tokens_ran = tokens_ran or method == 'textDocument/semanticTokens/full'
        end)
        return true, this
      end
      return { request = request, notify = function() return true end, is_closing = function() return false end, terminate = function() end }
    end,
  }, { bufnr = buf })
  vim.wait(2000, function() return tokens_ran end, 5)
  vim.cmd('redraw!')
  vim.wait(20)
  put(name, { ran = tokens_ran })
  marks(name, buf)
  messages(name)
  vim.lsp.semantic_tokens.enable(false, { bufnr = buf })
  vim.lsp.buf_detach_client(buf, id)
  vim.hl.priorities.semantic_tokens = before
end
for i, value in ipairs(odd) do
  -- A comparison with a value that is no number is the same Lua code in both.
  if type(value) == 'number' then tokens('semantic tokens ' .. i, value) end
end

-- Tree-sitter highlights: 'spell' and 'nospell' have a priority of their own.
vim.g._ts_force_sync_parsing = true
for _, group in ipairs({ '@nospell', '@keyword' }) do api.nvim_set_hl(0, group, { fg = 'Red', ctermfg = 1 }) end
local function highlight(name, query, priority)
  local buf = buffer({ '-- comment', 'local x = 1' })
  vim.treesitter.query.set('lua', 'highlights', query)
  local before = vim.hl.priorities.treesitter
  vim.hl.priorities.treesitter = priority or before
  try(name, vim.treesitter.start, buf, 'lua')
  vim.cmd('redraw!')
  put(name .. ' cells', { vim.fn.screenattr(1, 1), vim.fn.screenattr(2, 1), vim.fn.screenattr(2, 7) })
  messages(name)
  vim.treesitter.stop(buf)
  vim.hl.priorities.treesitter = before
end
for i, value in ipairs(odd) do
  if type(value) == 'number' then
    highlight('highlight ' .. i, '((identifier) @keyword)', value)
    highlight('highlight nospell ' .. i, '((comment) @nospell)', value)
    highlight('highlight set ' .. i, ('((comment) @comment (#set! priority "%s"))'):format(value))
    highlight('highlight set nospell ' .. i, ('((comment) @nospell (#set! @nospell priority "%s"))'):format(value))
  end
end

-- Injections: the root has no parent whose language it could take.
for name, query in vim.spairs({
  parent = '((string_content) @injection.content (#set! injection.parent))',
  parent_and_language = '((assignment_statement (variable_list) @injection.language (expression_list) @injection.content) (#set! injection.parent))',
  self_and_parent = '((string_content) @injection.content (#set! injection.self) (#set! injection.parent))',
  language_and_filename = '(assignment_statement (variable_list) @injection.language (expression_list (string content: (_) @injection.filename @injection.content)))',
  filename_and_language = '(assignment_statement (variable_list) @injection.filename (expression_list (string content: (_) @injection.language @injection.content)))',
}) do
  vim.treesitter.query.set('lua', 'injections', query)
  for kind, parser in vim.spairs({
    buffer = vim.treesitter.get_parser(buffer({ 'vim = "a.lua"', 'lua = "vim"' }), 'lua'),
    string = vim.treesitter.get_string_parser('vim = "a.lua"\nlua = "vim"', 'lua'),
  }) do
    try(('injection %s %s'):format(name, kind), function()
      parser:parse(true)
      local found = {}
      for lang, child in vim.spairs(parser:children()) do found[lang] = child:included_regions() end
      return found
    end)
  end
end
messages('injection')

-- Msgpack: where to start.
for i, start in ipairs({ 0 / 0, 0, -0.0, -1, 0.5, 1.5, 1, 2, 3, 1 / 0, -1 / 0, 2 ^ 53 }) do
  try('unpacker ' .. i, vim.mpack.Unpacker(), '\1\2', start)
  local session = vim.mpack.Session()
  try('session ' .. i, session.receive, session, '\148\0\1\161a\144', start)
end

-- The name of a function in an error in a fast event: its bytes, and where nvim cuts it.
local fast_ran
vim.uv.new_timer():start(0, 0, function()
  for _, name in ipairs({ 'getcwd\0extra', 'abc\0', '\0', '', 'abc\255def', '\237\160\128', '%s%d', ('x'):rep(99), ('x'):rep(100), ('x'):rep(101), ('y'):rep(300), ('é'):rep(51), ('é'):rep(50) .. '\0z' }) do
    try('fast ' .. #name, vim.call, name)
    try('fast fn ' .. #name, function() return vim.fn[name]() end)
  end
  try('fast api', api.nvim_get_current_buf)
  try('fast wait', vim.wait, 1)
  try('fast rpcrequest', vim.rpcrequest, 1, 'x')
  fast_ran = true
end)
vim.wait(2000, function() return fast_ran end, 1)

local file = assert(io.open(vim.env.RESULT, 'w'))
file:write(table.concat(out, '\n'), '\nend')
file:close()
"""


def rows(binary: Path) -> list[str]:
    with TemporaryDirectory(prefix="quick-way-") as home:
        script, result = Path(home) / "case.lua", Path(home) / "result"
        script.write_text(LUA, encoding="utf-8")
        command = [str(binary), "--clean", "--headless", "-n", "-i", "NONE", "-c", f"luafile {script}", "-c", "qa!"]
        env = editor_env(binary, home, RESULT=str(result))
        try:
            done = subprocess.run(command, env=env, cwd=home, capture_output=True, text=True, errors="replace", timeout=90)
        except subprocess.TimeoutExpired:
            return ["the editor did not end"]
        if not result.exists():
            return [f"exit {done.returncode}: {done.stderr.replace(home, 'HOME')[-1500:]}"]
        return result.read_text(encoding="utf-8").replace(home, "HOME").splitlines()


def main() -> int:
    mine, nvim = rows(Path(sys.argv[1]).resolve()), rows(pinned_nvim())
    if nvim[-1] != "end":
        print(f"FAIL: the oracle failed: {nvim[-1]}")
        return 1
    if mine == nvim:
        print(f"PASS: {len(nvim) - 1} rows equal nvim")
        return 0
    missing = [row for row in nvim if row not in set(mine)]
    added = [row for row in mine if row not in set(nvim)]
    for name, some in (("nvim", missing), ("rvim", added)):
        for row in some[:30]:
            print(f"  {name} {row[:300]}")
    print(f"FAIL: {len(missing)} rows of nvim are missing, {len(added)} are new")
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
