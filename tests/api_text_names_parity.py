#!/usr/bin/env python3
"""Names in the arguments of the API that have a NUL: what nvim compares up to the NUL and what with the length.

A text of the API has a length, and Neovim compares some of them as C strings and others as they are. Every
function and every field that takes a name gets it as it is, with a NUL, with a NUL and more, behind a NUL, in
the other case, cut off, longer and empty, from Lua and from another program. What the call gives and leaves
must be that of nvim 0.12.6.

Usage: api_text_names_parity.py [BINARY]
"""
from __future__ import annotations

import sys

from _same_answers import compare

SCRIPT = r"""
lua << EOF
local a, f = vim.api, vim.fn -- `a` is also the API as another program calls it
local out, rows = {}, {}
local function row(name, names, call) rows[#rows + 1] = { name, names, call } end
local function show(value)
  return (vim.inspect(value, { newline = ' ', indent = '' }):gsub('[^ -~]', function(c) return ('<%d>'):format(c:byte()) end)
    :gsub('0x%x+', '0x'):gsub('<function %d+>', '<function>'))
end
local function texts(name)
  local other = name:lower() == name and name:upper() or name:lower()
  return { name, name .. '\0', name .. '\0x', '\0', '\0' .. name, other, other .. '\0x', name:sub(1, -2), name:sub(1, 1) .. '\0' .. name:sub(2), name .. 'x', '' }
end

-- Windows.
local function float(config)
  return vim.tbl_extend('force', { relative = 'editor', row = 1, col = 1, width = 12, height = 3 }, config)
end
local function shown(window)
  local config = a.nvim_win_get_config(window)
  config.win = nil
  return { config, vim.wo[window].number, vim.wo[window].winhighlight, vim.wo[window].signcolumn }
end
local function open(config)
  local window = a.nvim_open_win(0, false, config)
  local seen = shown(window)
  a.nvim_win_close(window, true)
  return seen
end
local function set(config)
  local window = a.nvim_open_win(0, false, float { border = 'single' })
  local done, why = pcall(a.nvim_win_set_config, window, config)
  local seen = shown(window)
  a.nvim_win_close(window, true)
  return { done, why, seen }
end
local function window(field, names, config)
  row('open_win ' .. field, names, function(text) return open(config(text)) end)
  row('win_set_config ' .. field, names, function(text) return set(config(text)) end)
end
window('relative', { 'editor', 'win', 'cursor', 'mouse', 'tabline', 'laststatus' }, function(text) return float { relative = text } end)
window('anchor', { 'NW', 'NE', 'SW', 'SE' }, function(text) return float { anchor = text } end)
window('style', { 'minimal' }, function(text) return float { style = text } end)
window('border', { 'none', 'single', 'double', 'rounded', 'solid', 'shadow', 'bold' }, function(text) return float { border = text } end)
window('border character', { '+', 'ab', '\u{2500}' }, function(text) return float { border = { text } } end)
window('border character of two', { '+' }, function(text) return float { border = { text, '-' } } end)
window('border highlight', { 'ErrorMsg', 'NewGroup' }, function(text) return float { border = { { '+', text } } } end)
window('title', { 'a title' }, function(text) return float { border = 'single', title = text } end)
window('title chunk', { 'a title' }, function(text) return float { border = 'single', title = { { text, 'ErrorMsg' } } } end)
window('title highlight', { 'ErrorMsg' }, function(text) return float { border = 'single', title = { { 'text', text } } } end)
window('title highlights', { 'ErrorMsg' }, function(text) return float { border = 'single', title = { { 'text', { 'Search', text } } } } end)
window('footer', { 'a footer' }, function(text) return float { border = 'single', footer = text } end)
window('title_pos', { 'left', 'center', 'right' }, function(text) return float { border = 'single', title = 't', title_pos = text } end)
window('footer_pos', { 'left', 'center', 'right' }, function(text) return float { border = 'single', footer = 't', footer_pos = text } end)
row('open_win split', { 'left', 'right', 'above', 'below' }, function(text) return open { split = text, win = 0 } end)
row('win_set_config split', { 'left', 'right', 'above', 'below' }, function(text) return set { split = text, win = 0 } end)
row('open_win key', { 'border' }, function(text) return open(float { [text] = 'single' }) end)

-- Extmarks.
local space = a.nvim_create_namespace('names')
local function extmark(field, names, details)
  row('set_extmark ' .. field, names, function(text)
    a.nvim_buf_set_lines(0, 0, -1, true, { 'one line', 'and one' })
    a.nvim_buf_set_extmark(0, space, 0, 0, details(text))
    return a.nvim_buf_get_extmarks(0, space, 0, -1, { details = true })
  end)
end
local chunks = { { 'virtual', 'Search' } }
extmark('virt_text_pos', { 'eol', 'eol_right_align', 'overlay', 'right_align', 'inline' }, function(text) return { virt_text = chunks, virt_text_pos = text } end)
extmark('hl_mode', { 'replace', 'combine', 'blend' }, function(text) return { virt_text = chunks, hl_mode = text } end)
extmark('virt_lines_overflow', { 'scroll', 'wrap', 'auto', 'trunc' }, function(text) return { virt_lines = { chunks }, virt_lines_overflow = text } end)
for _, field in ipairs { 'hl_group', 'line_hl_group', 'number_hl_group', 'cursorline_hl_group', 'sign_hl_group' } do
  extmark(field, { 'ErrorMsg', 'MarkGroup' }, function(text) return { end_col = 3, sign_text = 's', [field] = text } end)
end
extmark('hl_group list', { 'ErrorMsg' }, function(text) return { end_col = 3, hl_group = { 'Search', text } } end)
extmark('virt_text', { 'virtual' }, function(text) return { virt_text = { { text, 'Search' }, { 'x' } } } end)
extmark('virt_text highlight', { 'ErrorMsg' }, function(text) return { virt_text = { { 'x', text }, { 'y', { 'Search', text } } } } end)
extmark('sign_text', { 's', 'ss', '\u{ac00}' }, function(text) return { sign_text = text } end)
extmark('conceal', { 'c', '\u{e9}' }, function(text) return { end_col = 3, conceal = text } end)
extmark('conceal_lines', { 'c' }, function(text) return { end_row = 1, conceal_lines = text } end)
extmark('url', { 'http://a.b' }, function(text) return { end_col = 3, url = text } end)
extmark('key', { 'priority' }, function(text) return { end_col = 3, [text] = 7 } end)
row('get_extmarks type', { 'sign', 'virt_text', 'virt_lines', 'highlight' }, function(text)
  a.nvim_buf_set_lines(0, 0, -1, true, { 'one line', 'and one' })
  a.nvim_buf_set_extmark(0, space, 0, 0, { sign_text = 's' })
  a.nvim_buf_set_extmark(0, space, 0, 1, { virt_text = chunks })
  a.nvim_buf_set_extmark(0, space, 0, 2, { virt_lines = { chunks } })
  a.nvim_buf_set_extmark(0, space, 0, 3, { end_col = 5, hl_group = 'Search' })
  return #a.nvim_buf_get_extmarks(0, space, 0, -1, { type = text })
end)
row('create_namespace', { 'names' }, function(text)
  local id = a.nvim_create_namespace(text)
  local known = {}
  for name, there in pairs(a.nvim_get_namespaces()) do
    if there == id then known[#known + 1] = name end
  end
  return { id == space, known }
end)
row('buf_add_highlight', { 'ErrorMsg', 'LineGroup' }, function(text)
  a.nvim_buf_set_lines(0, 0, -1, true, { 'one line' })
  a.nvim_buf_add_highlight(0, space, text, 0, 0, 3)
  return a.nvim_buf_get_extmarks(0, space, 0, -1, { details = true })
end)

-- Autocommands.
local function commands(what)
  local seen = {}
  for _, command in ipairs(a.nvim_get_autocmds(what)) do
    seen[#seen + 1] = { command.event, command.pattern, command.group_name, command.command, command.desc, type(command.callback) == 'string' and command.callback }
  end
  return seen
end
local function group(call)
  return function(text)
    local id = a.nvim_create_augroup('names', {})
    a.nvim_create_autocmd('User', { group = id, pattern = { 'one', 'two' }, command = 'let g:ran = get(g:, "ran", 0) + 1', desc = 'first' })
    a.nvim_create_autocmd({ 'BufEnter', 'FileType' }, { group = id, pattern = '*.names', command = 'let g:ran = 10' })
    local done, given = pcall(call, text, id)
    return { done, type(given) == 'number' and 'a number' or given, vim.g.ran, commands { group = id } }
  end
end
row('create_autocmd event', { 'BufEnter', 'User' }, group(function(text, id) return a.nvim_create_autocmd(text, { group = id, command = '1' }) end))
row('create_autocmd events', { 'BufEnter' }, group(function(text, id) return a.nvim_create_autocmd({ 'BufLeave', text }, { group = id, command = '1' }) end))
row('create_autocmd pattern', { 'one', '*.c,*.h', '{a,b}' }, group(function(text, id) return a.nvim_create_autocmd('User', { group = id, pattern = text, command = '1' }) end))
row('create_autocmd patterns', { 'one' }, group(function(text, id) return a.nvim_create_autocmd('User', { group = id, pattern = { 'x', text }, command = '1' }) end))
row('create_autocmd command', { 'let g:x = 1' }, group(function(text, id) return a.nvim_create_autocmd('User', { group = id, command = text }) end))
row('create_autocmd callback', { 'Name' }, group(function(text, id) return a.nvim_create_autocmd('User', { group = id, callback = text }) end))
row('create_autocmd desc', { 'words' }, group(function(text, id) return a.nvim_create_autocmd('User', { group = id, command = '1', desc = text }) end))
row('create_autocmd group', { 'names' }, group(function(text) return a.nvim_create_autocmd('User', { group = text, command = '1' }) end))
row('get_autocmds event', { 'User', 'BufEnter' }, group(function(text) return commands { group = 'names', event = text } end))
row('get_autocmds events', { 'User' }, group(function(text) return commands { group = 'names', event = { 'FileType', text } } end))
row('get_autocmds pattern', { 'one', '*.names' }, group(function(text) return commands { group = 'names', pattern = text } end))
row('get_autocmds patterns', { 'one' }, group(function(text) return commands { group = 'names', pattern = { 'two', text } } end))
row('get_autocmds group', { 'names' }, group(function(text) return commands { group = text } end))
row('clear_autocmds event', { 'User' }, group(function(text) return a.nvim_clear_autocmds { group = 'names', event = text } end))
row('clear_autocmds pattern', { 'one' }, group(function(text) return a.nvim_clear_autocmds { group = 'names', event = 'User', pattern = text } end))
row('clear_autocmds group', { 'names' }, group(function(text) return a.nvim_clear_autocmds { group = text } end))
row('exec_autocmds event', { 'User', 'FileType' }, group(function(text) return a.nvim_exec_autocmds(text, { group = 'names', pattern = 'one' }) end))
row('exec_autocmds pattern', { 'one', 'x.names' }, group(function(text) return a.nvim_exec_autocmds('User', { group = 'names', pattern = text }) end))
row('exec_autocmds group', { 'names' }, group(function(text) return a.nvim_exec_autocmds('User', { group = text, pattern = 'one' }) end))
row('create_augroup', { 'names' }, group(function(text, id) return a.nvim_create_augroup(text, { clear = false }) == id end))
row('del_augroup_by_name', { 'names' }, group(function(text) return a.nvim_del_augroup_by_name(text) end))

-- Options.
row('get_option_value', { 'shiftwidth', 'sw', 'filetype', 'path' }, function(text) return a.nvim_get_option_value(text, {}) end)
row('get_option_value scope', { 'local', 'global' }, function(text)
  a.nvim_set_option_value('shiftwidth', 3, { scope = 'local' })
  return a.nvim_get_option_value('shiftwidth', { scope = text })
end)
row('get_option_value filetype', { 'make', 'c' }, function(text) return a.nvim_get_option_value('commentstring', { filetype = text }) end)
row('set_option_value', { 'shiftwidth', 'sw' }, function(text)
  a.nvim_set_option_value(text, 5, {})
  return vim.o.shiftwidth
end)
row('set_option_value scope', { 'local', 'global' }, function(text)
  a.nvim_set_option_value('shiftwidth', 5, { scope = text })
  return { vim.go.shiftwidth, vim.bo.shiftwidth }
end)
for option, names in pairs {
  path = { 'a,b' }, virtualedit = { 'all', 'block,insert' }, filetype = { 'names' }, background = { 'dark' }, signcolumn = { 'yes', 'auto:2' },
  fillchars = { 'eob:x' }, listchars = { 'tab:>-' }, guicursor = { 'a:block' }, winhighlight = { 'Normal:Search' }, backspace = { 'indent' },
  fileformat = { 'dos' }, encoding = { 'utf-8' }, bufhidden = { 'hide' }, completeopt = { 'menu' }, whichwrap = { 'b,s' }, statusline = { '%f' },
  matchpairs = { '<:>' }, winborder = { 'shadow', 'none', '+,-,+,|,+,-,+,|' }, pumborder = { 'shadow', 'single' }, spelllang = { 'en' }, keymodel = { 'startsel' }, foldmethod = { 'manual' }, syntax = { 'off' }, shada = { "'100" },
} do
  row('set_option_value ' .. option, names, function(text)
    a.nvim_set_option_value(option, text, {})
    return vim.o[option]
  end)
end
row('get_option_info2', { 'shiftwidth', 'sw' }, function(text) return a.nvim_get_option_info2(text, {}).name end)
row('get_option_info2 scope', { 'local', 'global' }, function(text) return a.nvim_get_option_info2('shiftwidth', { scope = text }).name end)
row('get_option_info', { 'shiftwidth' }, function(text) return a.nvim_get_option_info(text).name end)
row('get_option', { 'columns', 'shiftwidth' }, function(text) return a.nvim_get_option(text) end)
row('set_option', { 'shiftwidth' }, function(text)
  a.nvim_set_option(text, 6)
  return vim.go.shiftwidth
end)
row('buf_get_option', { 'shiftwidth' }, function(text) return a.nvim_buf_get_option(0, text) end)
row('buf_set_option', { 'shiftwidth' }, function(text)
  a.nvim_buf_set_option(0, text, 6)
  return vim.bo.shiftwidth
end)
row('win_get_option', { 'number' }, function(text) return a.nvim_win_get_option(0, text) end)
row('win_set_option', { 'number' }, function(text)
  a.nvim_win_set_option(0, text, true)
  return vim.wo.number
end)

-- Variables.
for scope, call in pairs { g = 'nvim_', b = 'nvim_buf_', w = 'nvim_win_', t = 'nvim_tabpage_' } do
  local function run(what, ...)
    if scope == 'g' then return a[call .. what .. '_var'](...) end
    return a[call .. what .. '_var'](0, ...)
  end
  local function kept() return f.sort(f.filter(f.keys(vim.fn.eval(scope .. ':')), 'v:val =~? "nam"')) end
  row(scope .. ' get_var', { 'named' }, function(text)
    run('set', 'named', 'value')
    return run('get', text)
  end)
  row(scope .. ' set_var', { 'named' }, function(text)
    run('set', 'named', 'value')
    run('set', text, 'new')
    return { run('get', 'named'), #kept() }
  end)
  row(scope .. ' del_var', { 'named' }, function(text)
    run('set', 'named', 'value')
    run('del', text)
    return #kept()
  end)
end
for scope, call in pairs { g = 'nvim_', b = 'nvim_buf_', w = 'nvim_win_', t = 'nvim_tabpage_' } do
  row(scope .. ' variable of this name', { 'named' }, function(text)
    vim.cmd(('call extend(%s:, {"heard": []}) | call dictwatcheradd(%s:, "*", "Heard")'):format(scope, scope))
    vim.g.told = {}
    local seen = {}
    local function run(what, ...)
      if scope == 'g' then return pcall(a[call .. what .. '_var'], ...) end
      return pcall(a[call .. what .. '_var'], 0, ...)
    end
    seen[1] = { run('set', text, 1) }
    seen[2] = { run('get', text) }
    seen[3] = { run('set', text, { 2 }) }
    seen[4] = { run('get', text) }
    seen[5] = vim[scope][text]
    seen[6] = { pcall(function() vim[scope][text] = 'again' end) }
    seen[7] = { run('get', text) }
    seen[8] = { run('del', text) }
    seen[9] = { run('get', text) }
    seen[10] = { pcall(function() vim[scope][text] = 3 end) }
    seen[11] = vim[scope][text]
    seen[12] = { pcall(function() vim[scope][text] = nil end) }
    seen[13] = { run('get', text) }
    vim.cmd(('call dictwatcherdel(%s:, "*", "Heard") | unlet %s:heard'):format(scope, scope))
    return { seen, vim.g.told }
  end)
end
row('set_var with this key', { 'key' }, function(text)
  a.nvim_set_var('named', { [text] = { [text] = text } })
  return { f.string(f.eval('g:named')), a.nvim_get_var('named'), vim.g.named, f.len(f.eval('g:named')), a.nvim_eval('has_key(g:named, "")') }
end)
row('exec_autocmds data', { 'key' }, function(text)
  local got
  local id = vim.api.nvim_create_autocmd('User', { pattern = 'data', callback = function(event) got = event.data end })
  a.nvim_exec_autocmds('User', { pattern = 'data', data = { [text] = text } })
  vim.api.nvim_del_autocmd(id)
  return got
end)
row('get_vvar', { 'count', 'errmsg' }, function(text) return a.nvim_get_vvar(text) end)
row('set_vvar', { 'errmsg', 'count' }, function(text)
  a.nvim_set_vvar(text, 'new')
  return vim.v.errmsg
end)
row('set_var value', { 'text' }, function(text)
  a.nvim_set_var('named', { text = text, list = { text } })
  return { f.string(vim.fn.eval('g:named')), a.nvim_get_var('named') }
end)

-- Commands.
local function command(call)
  return function(text)
    local done, given = pcall(call, text)
    local seen = {}
    for name, about in pairs(a.nvim_get_commands {}) do seen[name] = about end
    return { done, given, seen }
  end
end
local function user(field, names, options)
  row('create_user_command ' .. field, names, command(function(text) a.nvim_create_user_command('Named', 'let g:x = 1', options(text)) end))
end
row('create_user_command', { 'Named' }, command(function(text) a.nvim_create_user_command(text, 'let g:x = 1', {}) end))
row('create_user_command command', { 'let g:x = 2' }, command(function(text) a.nvim_create_user_command('Named', text, {}) end))
user('complete', { 'file', 'custom,Fn', 'customlist,Fn', 'lua', 'buffer', 'filetype' }, function(text) return { nargs = 1, complete = text } end)
-- nvim writes a NUL behind the name in the message, into a constant when that is empty.
user('addr', { 'lines', 'buffers', 'other', filled = true }, function(text) return { range = true, addr = text } end)
user('nargs', { '1', '*', '?', '+', '0' }, function(text) return { nargs = text } end)
user('range', { '%' }, function(text) return { range = text } end)
user('count', { '%' }, function(text) return { count = text } end)
row('create_user_command desc', { 'words' }, command(function(text) vim.api.nvim_create_user_command('Named', function() end, { desc = text }) end))
row('del_user_command', { 'Named' }, command(function(text)
  a.nvim_create_user_command('Named', 'let g:x = 1', {})
  a.nvim_del_user_command(text)
end))
row('buf_del_user_command', { 'Named' }, command(function(text)
  a.nvim_buf_create_user_command(0, 'Named', 'let g:x = 1', {})
  a.nvim_buf_del_user_command(0, text)
end))
row('cmd', { 'echo', 'ec', 'Named', 'buffers' }, function(text)
  a.nvim_create_user_command('Named', 'echo 5', {})
  return a.nvim_cmd({ cmd = text }, { output = true })
end)
row('cmd args', { 'one' }, function(text)
  a.nvim_create_user_command('Named', 'echo <q-args>', { nargs = '*' })
  return a.nvim_cmd({ cmd = 'Named', args = { 'first', text } }, { output = true })
end)
row('cmd args of echo', { '"one"' }, function(text) return a.nvim_cmd({ cmd = 'echo', args = { text } }, { output = true }) end)
row('cmd args of edit', { 'some.file' }, function(text)
  a.nvim_cmd({ cmd = 'edit', args = { text } }, {})
  return f.bufname()
end)
row('cmd count', { '3' }, function(text)
  a.nvim_create_user_command('Named', 'echo <count>', { count = 0 })
  return a.nvim_cmd({ cmd = 'Named', args = { text } }, { output = true })
end)
row('cmd reg', { 'a', '"' }, function(text)
  a.nvim_create_user_command('Named', 'echo "<register>"', { register = true })
  return a.nvim_cmd({ cmd = 'Named', reg = text }, { output = true })
end)
row('cmd nargs', { '?' }, function(text) return a.nvim_cmd({ cmd = 'echo', nargs = text }, { output = true }) end)
row('cmd addr', { 'line' }, function(text) return a.nvim_cmd({ cmd = 'echo', addr = text }, { output = true }) end)
row('cmd nextcmd', { 'echo 1' }, function(text) return a.nvim_cmd({ cmd = 'echo', nextcmd = text }, { output = true }) end)
row('cmd mods.split', { 'botright', 'topleft', 'belowright', 'aboveleft', 'rightbelow', 'leftabove' }, function(text)
  vim.cmd('vsplit')
  local _, why = pcall(a.nvim_cmd, { cmd = 'split', mods = { split = text } }, {})
  local seen = { why, f.winnr(), f.winwidth(0), f.winheight(0) }
  vim.cmd('only!')
  return seen
end)
row('cmd mods.filter', { 'one' }, function(text)
  vim.g.one, vim.g.two = 1, 2
  return a.nvim_cmd({ cmd = 'let', args = { 'g:' }, mods = { filter = { pattern = text } } }, { output = true })
end)
row('parse_cmd', { 'echo 1', 'botright split x', '1,2print | echo' }, function(text) return a.nvim_parse_cmd(text, {}) end)

-- Highlights.
row('get_hl_by_name', { 'ErrorMsg' }, function(text) return a.nvim_get_hl_by_name(text, true) end)
row('get_hl_id_by_name', { 'ErrorMsg', 'IdGroup' }, function(text)
  local id = a.nvim_get_hl_id_by_name(text)
  return { id == f.hlID('ErrorMsg'), f.synIDattr(id, 'name') }
end)
row('get_hl name', { 'ErrorMsg', 'HlGroup' }, function(text) return { a.nvim_get_hl(0, { name = text }), a.nvim_get_hl(0, { name = text, create = false }) } end)
row('set_hl', { 'SetGroup' }, function(text)
  a.nvim_set_hl(0, 'SetGroup', {})
  a.nvim_set_hl(0, text, { bold = true })
  return a.nvim_get_hl(0, { name = 'SetGroup' })
end)
for field, names in pairs {
  link = { 'ErrorMsg' }, link_global = { 'ErrorMsg' }, fg = { 'red', '#102030', 'fg', 'NONE' }, bg = { 'red', 'bg' }, sp = { 'red' }, foreground = { 'red' },
  ctermfg = { 'red', '12', 'NONE' }, ctermbg = { 'red' },
} do
  row('set_hl ' .. field, names, function(text)
    local where = field == 'link_global' and space or 0
    a.nvim_set_hl(where, 'SetGroup', { [field] = text })
    return a.nvim_get_hl(where, { name = 'SetGroup' })
  end)
end
row('get_color_by_name', { 'red', 'Red', '#102030', 'NONE' }, function(text) return a.nvim_get_color_by_name(text) end)

-- Mappings.
local function maps()
  local seen = {}
  for _, mode in ipairs { 'n', 'i', 'x', 'c', 'ia' } do
    for _, map in ipairs(a.nvim_get_keymap(mode)) do
      if map.lhs:find('zq') then seen[#seen + 1] = { mode, map.mode, map.lhs, map.rhs, map.desc, map.lhsraw } end
    end
  end
  return seen
end
row('set_keymap mode', { 'n', 'v', '!', 'ia', '!a', 'l', 'i' }, function(text)
  a.nvim_set_keymap(text, 'zq', 'x', {})
  return maps()
end)
row('set_keymap lhs', { 'zq', 'zq<CR>', '<C-X>zq', endless = true }, function(text)
  a.nvim_set_keymap('n', text, 'x', {})
  return maps()
end)
row('set_keymap rhs', { 'x', '<Nop>', 'a<CR>b', endless = true }, function(text)
  a.nvim_set_keymap('n', 'zq', text, {})
  return maps()
end)
row('set_keymap desc', { 'words' }, function(text)
  a.nvim_set_keymap('n', 'zq', 'x', { desc = text })
  return maps()
end)
-- nvim does not end when it looks for the names of keys and finds a NUL.
row('del_keymap', { 'zq', endless = true }, function(text)
  a.nvim_set_keymap('n', 'zq', 'x', {})
  local _, why = pcall(a.nvim_del_keymap, 'n', text)
  return { why, maps() }
end)
row('del_keymap mode', { 'n', 'ia' }, function(text)
  a.nvim_set_keymap('n', 'zq', 'x', {})
  a.nvim_set_keymap('ia', 'zq', 'x', {})
  local _, why = pcall(a.nvim_del_keymap, text, 'zq')
  return { why, maps() }
end)
row('get_keymap', { 'n', 'ia' }, function(text)
  a.nvim_set_keymap('n', 'zq', 'x', {})
  a.nvim_set_keymap('ia', 'zq', 'x', {})
  a.nvim_set_keymap('ia', 'zp', 'x', {})
  return #vim.tbl_filter(function(map) return map.lhs:find('^z') end, a.nvim_get_keymap(text))
end)

-- Marks, registers, input.
row('get_mark', { 'A' }, function(text)
  a.nvim_buf_set_mark(0, 'A', 1, 0, {})
  return a.nvim_get_mark(text, {})[1]
end)
row('del_mark', { 'A' }, function(text) return a.nvim_del_mark(text) end)
row('buf_get_mark', { 'a', '[' }, function(text) return a.nvim_buf_get_mark(0, text) end)
row('buf_set_mark', { 'a' }, function(text) return { a.nvim_buf_set_mark(0, text, 1, 0, {}), a.nvim_buf_get_mark(0, 'a') } end)
row('buf_del_mark', { 'a' }, function(text) return a.nvim_buf_del_mark(0, text) end)
row('put type', { 'c', 'l', 'b', 'b12', 'v', 'V', '' }, function(text)
  a.nvim_buf_set_lines(0, 0, -1, true, { 'one' })
  a.nvim_put({ 'x', 'yy' }, text, true, true)
  return { a.nvim_buf_get_lines(0, 0, -1, true), a.nvim_win_get_cursor(0) }
end)
row('put', { 'words' }, function(text)
  a.nvim_buf_set_lines(0, 0, -1, true, { 'one' })
  a.nvim_put({ text, 'yy' }, 'c', true, true)
  return a.nvim_buf_get_lines(0, 0, -1, true)
end)
row('paste', { 'words', 'a\r\nb' }, function(text)
  a.nvim_buf_set_lines(0, 0, -1, true, { 'one' })
  return { a.nvim_paste(text, true, -1), a.nvim_buf_get_lines(0, 0, -1, true) }
end)
row('feedkeys', { 'ihello', 'x' }, function(text)
  a.nvim_buf_set_lines(0, 0, -1, true, { 'one two' })
  a.nvim_feedkeys(text, 'xt', false)
  return a.nvim_buf_get_lines(0, 0, -1, true)
end)
row('feedkeys mode', { 'x', 'nx', 'tx', 'xi' }, function(text)
  a.nvim_buf_set_lines(0, 0, -1, true, { 'one two' })
  a.nvim_set_keymap('n', 'x', 'dw', {})
  a.nvim_feedkeys('x', text, false)
  a.nvim_feedkeys('', 'x', false)
  return a.nvim_buf_get_lines(0, 0, -1, true)
end)
row('input', { 'abc', '<CR>' }, function(text)
  local given = a.nvim_input(text)
  while f.getcharstr(0) ~= '' do end
  return given
end)
row('input_mouse button', { 'left', 'middle', 'right', 'wheel', 'x1', 'x2', 'move' }, function(text)
  local done, why = pcall(a.nvim_input_mouse, text, text:find('wheel') and 'up' or 'press', '', 0, 0, 0)
  local got = f.keytrans(f.getcharstr(0))
  while f.getcharstr(0) ~= '' do end
  return { done, why, got }
end)
row('input_mouse action', { 'press', 'drag', 'release' }, function(text)
  local done, why = pcall(a.nvim_input_mouse, 'left', text, '', 0, 0, 0)
  local got = f.keytrans(f.getcharstr(0))
  while f.getcharstr(0) ~= '' do end
  return { done, why, got }
end)
row('input_mouse wheel', { 'up', 'down', 'left', 'right' }, function(text)
  local done, why = pcall(a.nvim_input_mouse, 'wheel', text, '', 0, 0, 0)
  local got = f.keytrans(f.getcharstr(0))
  while f.getcharstr(0) ~= '' do end
  return { done, why, got }
end)
row('input_mouse modifier', { 'C', 'S-', 'CS', 'c-a' }, function(text)
  local done, why = pcall(a.nvim_input_mouse, 'left', 'press', text, 0, 0, 0)
  local got = f.keytrans(f.getcharstr(0))
  while f.getcharstr(0) ~= '' do end
  return { done, why, got }
end)
row('replace_termcodes', { 'a<CR>b', '<lt>', '<C-Space>', endless = true }, function(text) return a.nvim_replace_termcodes(text, true, true, true) end)

-- Texts that run or are shown.
row('exec2', { 'echo 1' }, function(text) return a.nvim_exec2(text, { output = true }) end)
row('command', { 'let g:x = 1' }, function(text)
  a.nvim_command(text)
  return vim.g.x
end)
row('eval', { '1 + 2', '"text"' }, function(text) return a.nvim_eval(text) end)
row('call_function', { 'abs', 'strlen', 'NameFn' }, function(text) return a.nvim_call_function(text, { '-3' }) end)
row('call_function argument', { 'words' }, function(text) return a.nvim_call_function('string', { text }) end)
row('call_dict_function', { 'Fn' }, function(text)
  vim.cmd("let g:object = {'v': 5}\nfunction! g:object.Fn(...) dict\nreturn self.v\nendfunction")
  return a.nvim_call_dict_function('g:object', text, {})
end)
row('call_dict_function object', { 'g:object' }, function(text)
  vim.cmd("let g:object = {'v': 5}\nfunction! g:object.Fn(...) dict\nreturn self.v\nendfunction")
  return a.nvim_call_dict_function(text, 'Fn', {})
end)
row('parse_expression', { '1 + a', 'f(x)' }, function(text) return a.nvim_parse_expression(text, '', true) end)
row('parse_expression flags', { 'm', 'E', 'l', 'mE' }, function(text) return a.nvim_parse_expression('a b', text, false) end)
row('strwidth', { 'words', '\t' }, function(text) return a.nvim_strwidth(text) end)
row('get_runtime_file', { 'filetype.lua', 'syntax/lua.vim' }, function(text) return #a.nvim_get_runtime_file(text, true) end)
row('set_current_dir', { '/', '/tmp' }, function(text)
  local before = f.getcwd()
  a.nvim_set_current_dir(text)
  local seen = f.getcwd()
  vim.cmd.cd(before)
  return seen
end)
row('get_context', { 'regs', 'jumps', 'bufs', 'gvars', 'sfuncs', 'funcs' }, function(text) return f.sort(vim.tbl_keys(a.nvim_get_context { types = { text } })) end)
row('eval_statusline', { 'a%=b', '%f', '%!1' }, function(text) return a.nvim_eval_statusline(text, { maxwidth = 20, highlights = true }) end)
row('eval_statusline fillchar', { '-', '\u{2500}' }, function(text) return a.nvim_eval_statusline('a%=b', { maxwidth = 9, fillchar = text }) end)
local function message(call)
  return function(text)
    local got = {}
    local id = vim.api.nvim_create_autocmd('Progress', { callback = function(event) got[#got + 1] = event.data end })
    vim.cmd('messages clear')
    local done, why = pcall(call, text)
    vim.api.nvim_del_autocmd(id)
    return { done, why, got, f.execute('messages') }
  end
end
row('echo', { 'words' }, message(function(text) a.nvim_echo({ { text }, { 'x', 'ErrorMsg' } }, true, {}) end))
row('echo highlight', { 'ErrorMsg' }, message(function(text) a.nvim_echo({ { 'x', text } }, true, {}) end))
row('echo kind', { 'progress', 'echo' }, message(function(text) a.nvim_echo({ { 'x' } }, true, { kind = text, status = 'running', source = 'me', title = 't', percent = 5 }) end))
row('echo status', { 'success', 'failed', 'running', 'cancel' }, message(function(text) a.nvim_echo({ { 'x' } }, true, { kind = 'progress', source = 'me', status = text }) end))
row('echo source', { 'me', 'nvim' }, message(function(text) a.nvim_echo({ { 'x' } }, true, { kind = 'progress', source = text, status = 'running' }) end))
row('echo title', { 'words' }, message(function(text) a.nvim_echo({ { 'x' } }, true, { kind = 'progress', source = 'me', title = text, status = 'running' }) end))
row('echo id', { 'words' }, message(function(text) return a.nvim_echo({ { 'x' } }, true, { id = text }) end))
row('out_write', { 'words\n' }, message(function(text) a.nvim_out_write(text) end))
row('err_writeln', { 'words' }, message(function(text) a.nvim_err_writeln(text) end))

-- Buffers.
row('buf_set_name', { 'a name' }, function(text)
  local buffer = a.nvim_create_buf(true, false)
  a.nvim_buf_set_name(buffer, text)
  return f.fnamemodify(a.nvim_buf_get_name(buffer), ':t')
end)
row('buf_set_lines', { 'words' }, function(text)
  a.nvim_buf_set_lines(0, 0, -1, true, { text, 'x' })
  return { a.nvim_buf_get_lines(0, 0, -1, true), a.nvim_buf_get_text(0, 0, 0, 0, -1, {}) }
end)
row('buf_set_text', { 'words' }, function(text)
  a.nvim_buf_set_lines(0, 0, -1, true, { 'one two' })
  a.nvim_buf_set_text(0, 0, 1, 0, 3, { text, 'x' })
  return a.nvim_buf_get_lines(0, 0, -1, true)
end)
row('set_current_line', { 'words' }, function(text)
  a.nvim_set_current_line(text)
  return a.nvim_get_current_line()
end)
row('buf_set_keymap mode', { 'n', 'ia', '!' }, function(text)
  a.nvim_buf_set_keymap(0, text, 'zq', 'x', {})
  local seen = {}
  for _, mode in ipairs { 'n', 'i', 'c', 'ia' } do seen[mode] = #a.nvim_buf_get_keymap(0, mode) end
  return { seen, #a.nvim_buf_get_keymap(0, text), a.nvim_buf_del_keymap(0, text, 'zq') }
end)
row('buf_set_virtual_text', { 'virtual', 'ErrorMsg' }, function(text)
  a.nvim_buf_set_virtual_text(0, space, 0, { { text, text } }, {})
  return a.nvim_buf_get_extmarks(0, space, 0, -1, { details = true })
end)
row('open_term', { 'words' }, function(text)
  local channel = a.nvim_open_term(0, {})
  a.nvim_chan_send(channel, text .. 'y\r\n')
  f.wait(500, function() return f.getline(1) ~= '' end, 2)
  return a.nvim_buf_get_lines(0, 0, 2, true)
end)
row('load_context', { 'named' }, function(text)
  a.nvim_load_context { gvars = { '["' .. text .. '",5]' } }
  a.nvim_load_context { [text] = {} }
  return a.nvim_get_var('named')
end)
row('notify', { 'words' }, message(function(text) a.nvim_notify(text, 2, {}) end))
row('diff result_type', { 'unified', 'indices' }, function(text) return vim.text.diff('a\nb\n', 'a\nc\n', { result_type = text }) end)
row('diff algorithm', { 'myers', 'minimal', 'patience', 'histogram' }, function(text) return vim.text.diff('a\nb\n', 'a\nc\n', { algorithm = text }) end)

-- Another program, which gives its names by msgpack.
local address = f.serverstart(f.tempname())
local channel = f.sockconnect('pipe', address, { rpc = true })
local function remote(...) return vim.rpcrequest(channel, ...) end
local there = setmetatable({}, { __index = function(_, name) return function(...) return remote(name, ...) end end })
row('ui_attach', { 'rgb', 'ext_linegrid', 'ext_popupmenu', 'popupmenu_external', 'term_name', 'term_colors', 'stdin_tty' }, function(text)
  local done, why = pcall(remote, 'nvim_ui_attach', 80, 24, { [text] = text:find('name') and 'xterm' or text:find('colors') and 256 or true })
  local seen = a.nvim_list_uis()
  for _, ui in ipairs(seen) do ui.chan = nil end
  pcall(remote, 'nvim_ui_detach')
  return { done, why, seen }
end)
row('ui_attach term_name', { 'xterm' }, function(text)
  local done, why = pcall(remote, 'nvim_ui_attach', 80, 24, { term_name = text })
  local seen = (a.nvim_list_uis()[1] or {}).term_name
  pcall(remote, 'nvim_ui_detach')
  return { done, why, seen }
end)
row('ui_set_option', { 'rgb', 'ext_popupmenu', 'ext_linegrid' }, function(text)
  remote('nvim_ui_attach', 80, 24, {})
  local done, why = pcall(remote, 'nvim_ui_set_option', text, true)
  local seen = a.nvim_list_uis()
  for _, ui in ipairs(seen) do ui.chan = nil end
  pcall(remote, 'nvim_ui_detach')
  return { done, why, seen }
end)
row('ui_term_event', { 'termresponse' }, function(text)
  remote('nvim_ui_attach', 80, 24, {})
  local done, why = pcall(remote, 'nvim_ui_term_event', text, 'answer')
  pcall(remote, 'nvim_ui_detach')
  return { done, why, vim.v.termresponse }
end)
row('set_client_info', { 'names' }, function(text)
  remote('nvim_set_client_info', text, { major = 1, [text] = 2 }, 'remote', { [text] = { async = true } }, { [text] = text })
  for _, there in ipairs(a.nvim_list_chans()) do
    if there.client and there.client.type == 'remote' then return there.client end
  end
end)
row('set_client_info type', { 'remote', 'ui', 'embedder', 'host', 'plugin', 'msgpack-rpc' }, function(text)
  remote('nvim_set_client_info', 'names', {}, text, {}, {})
  local seen = {}
  for _, there in ipairs(a.nvim_list_chans()) do seen[#seen + 1] = there.client or 'none' end
  return seen
end)
row('call_atomic', { 'nvim_strwidth', 'nvim_none' }, function(text) return remote('nvim_call_atomic', { { text, { 'abc' } } }) end)
row('exec_lua', { 'return 5' }, function(text) return remote('nvim_exec_lua', text, {}) end)
row('execute_lua', { 'return 5' }, function(text) return remote('nvim_execute_lua', text, {}) end)
row('name_to_color', { 'red' }, function(text) return remote('vim_name_to_color', text) end)
row('a method', { 'nvim_strwidth', 'nvim_none' }, function(text) return remote(text, 'abc') end)

local function clean()
  pcall(a.nvim_del_augroup_by_name, 'names')
  vim.g.ran, vim.g.x = nil, nil
  for name in pairs(a.nvim_get_commands {}) do pcall(a.nvim_del_user_command, name) end
  pcall(a.nvim_buf_del_user_command, 0, 'Named')
  vim.cmd('silent! only! | silent! %bwipeout! | silent! delmarks! | silent! delmarks A-Z0-9 | silent! stopinsert')
  vim.cmd('silent! set path& virtualedit& background& signcolumn& fillchars& listchars& guicursor& winhighlight& backspace& encoding& bufhidden& completeopt& whichwrap& statusline& matchpairs& spelllang& keymodel& foldmethod& winborder& pumborder& shada& number& shiftwidth& filetype& syntax& fileformat&')
  vim.cmd('silent! nmapclear | silent! imapclear | silent! xmapclear | silent! smapclear | silent! omapclear | silent! cmapclear | silent! lmapclear | silent! iabclear | silent! cabclear')
  vim.v.errmsg = ''
end
table.sort(rows, function(x, y) return x[1] < y[1] end)
vim.cmd('function! Heard(dict, key, change)\nlet g:told += [[a:key, a:change]]\nendfunction')
vim.cmd('function! NameFn(...)\nreturn a:000\nendfunction')
for way, api in ipairs { vim.api, there } do
  for _, one in ipairs(rows) do
    for _, name in ipairs(one[2]) do
      for _, text in ipairs(texts(name)) do
        a = vim.api
        clean()
        a = api
        if not (one[2].filled and text:find('^%z*$') or one[2].endless and text:find('%z')) then
          out[#out + 1] = way .. ' ' .. one[1] .. ' ' .. show(text) .. ': ' .. show { pcall(one[3], text) }
        end
      end
    end
  end
end
vim.g.answers = out
EOF
let g:o = g:answers
"""

if __name__ == "__main__":
    raise SystemExit(compare(sys.argv, SCRIPT, seconds=120, loud=True))
