#!/usr/bin/env python3
"""Every text of the API with a NUL in it arrives as in nvim 0.12.6 (#729).

A text of the API has a length. nvim passes most of them on whole (lines, registers, channels, messages) and
reads others as C strings (names, enumerations). `nvim_chan_send()` lost all that came after the first NUL, and
a NUL at the end of what `nvim_input()` got stopped the editor. Each row gives four texts with a NUL to one argument
and compares what the call returns or leaves behind; the calls named rpc_* go to a child over msgpack.

usage: api_text_nul_parity.py <binary>
"""

import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ORACLE = Path(os.environ.get("ORACLE_NVIM", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
SCRIPT = r"""
local f, api, fn = io.open(vim.env.OUT, 'w'), vim.api, vim.fn
local function show(v) return (vim.inspect(v, { newline = ' ', indent = '' }):gsub('0x%x+', 'PTR')) end
local function W(...) f:write(...) f:write('\n') f:flush() end
local function reset()
  pcall(vim.cmd, 'silent! %bwipeout!') vim.v.errmsg = ''
  api.nvim_buf_set_lines(0, 0, -1, true, { 'abc', 'def' }) 
end
local function P(name, func, ...)
  local ok, r = pcall(func, ...)
  W(show(name):sub(1, 90), ' ', tostring(ok), ' ', show(r):sub(1, 600))
end
local function out(cmd) return api.nvim_exec2(cmd, { output = true }).output end
local texts = { 'a\0b', '\0a', 'a\0', '\0' }
local ns = api.nvim_create_namespace('x')
local function lines() return api.nvim_buf_get_lines(0, 0, -1, true) end
-- call, then the state it may have changed
local child = fn.jobstart({ vim.v.progpath, '--embed', '--headless', '-n', '-i', 'NONE', '--clean' }, { rpc = true })
local function rpc(...) return vim.rpcrequest(child, ...) end
local function cat(opts, s, send)
  local got, want = '', type(s) == 'table' and #table.concat(s, '\n') or #s + 1
  opts.on_stdout = function(_, d) got = got .. table.concat(d, '\r') end
  local job = fn.jobstart(opts.pty and { 'sh', '-c', 'stty raw -echo; echo go; cat' } or { 'cat' }, opts)
  if opts.pty then vim.wait(3000, function() return got:find('go') end, 5) vim.wait(30, function() end, 5) got = '' end
  local put = send or api.nvim_chan_send
  put(job, type(s) == 'table' and s or s .. 'x')
  vim.wait(3000, function() return #got >= want end, 5) fn.jobstop(job)
  return got
end
local rows = {
  set_lines = function(s) api.nvim_buf_set_lines(0, 0, 1, true, { s, 'x' .. s }) return lines() end,
  set_text = function(s) api.nvim_buf_set_text(0, 0, 1, 0, 2, { s, s }) return lines() end,
  set_current_line = function(s) api.nvim_set_current_line(s) return { lines(), api.nvim_get_current_line() } end,
  get_text = function(s) api.nvim_buf_set_lines(0, 0, 1, true, { s .. s }) return api.nvim_buf_get_text(0, 0, 0, 0, -1, {}) end,
  put_c = function(s) api.nvim_put({ s, s }, 'c', true, true) return lines() end,
  put_l = function(s) api.nvim_put({ s }, 'l', true, true) return lines() end,
  put_b = function(s) api.nvim_put({ s, 'yyy' }, 'b', true, true) return lines() end,
  put_type = function(s) api.nvim_put({ 'x' }, s, true, true) return lines() end,
  put_type2 = function(s) api.nvim_put({ 'x' }, 'c' .. s, true, true) return lines() end,
  put_type3 = function(s) api.nvim_put({ 'x' }, 'b1' .. s, true, true) return lines() end,
  paste = function(s) api.nvim_paste(s .. '\n' .. s, true, -1) return lines() end,
  paste_stream = function(s) api.nvim_paste(s, false, 1) api.nvim_paste(s, false, 2) api.nvim_paste(s, false, 3) return lines() end,
  feedkeys = function(s) api.nvim_feedkeys('i' .. s .. 'z', 'xn', false) return lines() end,
  feedkeys_mode = function(s) api.nvim_feedkeys('ix', 'xn' .. s, false) return lines() end,
  feedkeys_esc = function(s) api.nvim_feedkeys('ix' .. s, 'xn', true) return lines() end,
  input = function(s) return api.nvim_input(s) end,
  input_mouse_b = function(s) return api.nvim_input_mouse(s, 'press', '', 0, 0, 0) end,
  input_mouse_b2 = function(s) return api.nvim_input_mouse('left' .. s, 'press', '', 0, 0, 0) end,
  input_mouse_a = function(s) return api.nvim_input_mouse('left', s, '', 0, 0, 0) end,
  input_mouse_a2 = function(s) return api.nvim_input_mouse('left', 'press' .. s, '', 0, 0, 0) end,
  input_mouse_m = function(s) return api.nvim_input_mouse('left', 'press', s, 0, 0, 0) end,
  input_mouse_m2 = function(s) return api.nvim_input_mouse('left', 'press', 'C' .. s, 0, 0, 0) end,
  echo = function(s) api.nvim_echo({ { s }, { 'x', 'Normal' .. s } }, true, {}) return out('messages') end,
  echo_err = function(s) api.nvim_echo({ { s } }, true, { err = true }) return { out('messages'), vim.v.errmsg } end,
  echo_verbose = function(s) api.nvim_echo({ { s } }, true, { verbose = true }) return out('messages') end,
  echo_kind = function(s) return api.nvim_echo({ { s } }, true, { kind = 'k' .. s, id = s }) end,
  echo_progress = function(s) return api.nvim_echo({ { s } }, true, { kind = 'progress', id = 'i' .. s, title = s, status = 'running', source = s }) end,
  echo_status = function(s) return api.nvim_echo({ { s } }, true, { kind = 'progress', status = s, source = 'x' }) end,
  out_write = function(s) api.nvim_out_write(s .. '\n') return out('messages') end,
  err_write = function(s) api.nvim_err_write(s .. '\n') return { out('messages'), vim.v.errmsg } end,
  err_writeln = function(s) api.nvim_err_writeln(s) return { out('messages'), vim.v.errmsg } end,
  notify = function(s) return api.nvim_notify(s, 2, {}) end,
  set_var = function(s) api.nvim_set_var('v' .. s, 1) return { fn.exists('g:v'), fn.exists('g:va'), api.nvim_get_var('v' .. s) } end,
  set_var_value = function(s) api.nvim_set_var('vv', s) return { fn.type(vim.g.vv), api.nvim_get_var('vv'), fn.string(vim.g.vv), api.nvim_eval('g:vv') } end,
  set_var_list = function(s) api.nvim_set_var('vv', { s, [2] = { k = s } }) return { api.nvim_get_var('vv'), api.nvim_eval('string(g:vv)') } end,
  set_var_dict = function(s) api.nvim_set_var('vv', { ['k' .. s] = s }) return { api.nvim_get_var('vv'), api.nvim_eval('string(g:vv)') } end,
  del_var = function(s) api.nvim_set_var('va', 1) api.nvim_del_var('va' .. s) return fn.exists('g:va') end,
  buf_var = function(s) api.nvim_buf_set_var(0, 'q' .. s, s) return { vim.b.q, api.nvim_eval('string(b:)') } end,
  win_var = function(s) api.nvim_win_set_var(0, 'q' .. s, s) return { api.nvim_eval('string(w:)') } end,
  tab_var = function(s) api.nvim_tabpage_set_var(0, 'q' .. s, s) return { api.nvim_eval('string(t:)') } end,
  vvar = function(s) api.nvim_set_vvar('errmsg', s) return { vim.v.errmsg, api.nvim_get_vvar('errmsg' .. s) } end,
  buf_set_name = function(s) api.nvim_buf_set_name(0, 'n' .. s) return fn.fnamemodify(api.nvim_buf_get_name(0), ':t') end,
  option_value = function(s) api.nvim_set_option_value('titlestring', 'x' .. s, {}) return { vim.o.titlestring, #vim.o.titlestring } end,
  option_value2 = function(s) api.nvim_set_option_value('titlestring' .. s, 'x', {}) return vim.o.titlestring end,
  option_value3 = function(s) api.nvim_set_option_value('filetype', 'x' .. s, { buf = 0 }) return vim.bo.filetype end,
  option_scope = function(s) return api.nvim_get_option_value('titlestring', { scope = 'global' .. s }) end,
  option_ft = function(s) return api.nvim_get_option_value('formatoptions', { filetype = 'lua' .. s }) end,
  option_info = function(s) return api.nvim_get_option_info2('titlestring' .. s, {}).name end,
  option_info_old = function(s) return api.nvim_get_option_info('titlestring' .. s).name end,
  get_option = function(s) api.nvim_set_option('titlestring', s) return api.nvim_get_option('titlestring' .. s) end,
  buf_option = function(s) api.nvim_buf_set_option(0, 'commentstring', '%s' .. s) return api.nvim_buf_get_option(0, 'commentstring' .. s) end,
  win_option = function(s) api.nvim_win_set_option(0, 'statusline', 'x' .. s) return api.nvim_win_get_option(0, 'statusline' .. s) end,
  command = function(s) api.nvim_command('let g:cc = "x' .. s .. '"') return vim.g.cc end,
  exec2 = function(s) return api.nvim_exec2('echo 1\necho "x' .. s .. '"\necho 3', { output = true }) end,
  exec = function(s) return api.nvim_exec('echo 1\necho 2 |' .. s, true) end,
  eval = function(s) return api.nvim_eval('1 + 1' .. s .. '+') end,
  eval_err = function(s) return api.nvim_eval('zz' .. s) end,
  exec_lua = function(s) return api.nvim_exec_lua('return "x' .. s .. '", 2', {}) end,
  exec_lua_arg = function(s) return api.nvim_exec_lua('return {#(...), ...}', { s }) end,
  exec_lua_err = function(s) return api.nvim_exec_lua('error("x' .. s .. '")', {}) end,
  exec_lua_syn = function(s) return api.nvim_exec_lua('x x' .. s, {}) end,
  call_function = function(s) return api.nvim_call_function('strlen' .. s, { 'abc' }) end,
  call_function_arg = function(s) return api.nvim_call_function('len', { s }) end,
  call_function_echo = function(s) return api.nvim_call_function('string', { { s, { s } } }) end,
  call_dict = function(s) return api.nvim_call_dict_function('{"f": function("len")}', 'f' .. s, { 'abc' }) end,
  call_dict2 = function(s) return api.nvim_call_dict_function('{"f": function("len")}' .. s, 'f', { 'abc' }) end,
  strwidth = function(s) return api.nvim_strwidth('xy' .. s) end,
  color = function(s) return api.nvim_get_color_by_name('red' .. s) end,
  runtime_file = function(s) return #api.nvim_get_runtime_file('autoload/dist/ft.vim' .. s, true) end,
  runtime_file2 = function(s) return #api.nvim_get_runtime_file('plugin/*.vim' .. s, true) end,
  runtime_named = function(s) return #api.nvim__get_runtime({ 'lua/vim/shared.lua' .. s }, true, {}) end,
  parse_cmd = function(s) return api.nvim_parse_cmd('echo 1' .. s, {}) end,
  parse_cmd2 = function(s) return api.nvim_parse_cmd('s/x/' .. s, {}) end,
  cmd = function(s) return api.nvim_cmd({ cmd = 'echo' .. s, args = { '1' } }, { output = true }) end,
  cmd_arg = function(s) return api.nvim_cmd({ cmd = 'echo', args = { '"x' .. s .. 'y"' } }, { output = true }) end,
  cmd_arg2 = function(s) return api.nvim_cmd({ cmd = 'echo', args = { '1', s, '2' } }, { output = true }) end,
  cmd_magic = function(s) return api.nvim_cmd({ cmd = 'edit', args = { 'f' .. s } }, { output = true }), fn.bufname() end,
  cmd_reg = function(s) return api.nvim_cmd({ cmd = 'yank', reg = 'a' .. s }, { output = true }) end,
  cmd_ok = function(s) return api.nvim_cmd({ cmd = 'echo', args = { '1' }, addr = 'line', nextcmd = 'x' .. s, nargs = '*' }, { output = true }) end,
  cmd_mods = function(s) return api.nvim_cmd({ cmd = 'echo', args = { '1' }, mods = { filter = { pattern = 'x' .. s } } }, { output = true }) end,
  cmd_split = function(s) return api.nvim_cmd({ cmd = 'echo', args = { '1' }, mods = { split = 'topleft' .. s } }, { output = true }) end,
  create_cmd_nargs = function(s) return api.nvim_create_user_command('Xn', 'echo 1', { nargs = '*' .. s }) end,
  create_cmd_user = function(s) return api.nvim_create_user_command('Xn', 'echo 1', { nargs = '*', complete = 'custom' .. s }) end,
  cmd_addr = function(s) return api.nvim_cmd({ cmd = 'echo', args = { '1' }, addr = 'line' .. s, nargs = '*' .. s, nextcmd = 'x' .. s }, { output = true }) end,
  create_cmd = function(s) api.nvim_create_user_command('Xx' .. s, 'echo 7' .. s, {}) return vim.inspect(api.nvim_get_commands({}).Xx or api.nvim_get_commands({}).Xxa) end,
  create_cmd_bufonly = function(s) api.nvim_buf_create_user_command(0, 'Xy', function(o) vim.g.xo = o.args end, { nargs = '*', desc = 'd' .. s, complete = 'file' .. s, addr = 'lines' }) return vim.inspect(api.nvim_buf_get_commands(0, {}).Xy) end,
  create_cmd_opts = function(s) api.nvim_create_user_command('Xz', 'echo 1', { nargs = '*', desc = 'd' .. s, preview = nil }) return vim.inspect(api.nvim_get_commands({}).Xz) end,
  create_cmd_compl = function(s) api.nvim_create_user_command('Xq', 'echo 1', { nargs = '*', complete = 'customlist,Foo' .. s }) return vim.inspect(api.nvim_get_commands({}).Xq) end,
  create_cmd_addr = function(s) api.nvim_create_user_command('Xw', 'echo 1', { range = true, addr = 'lines' .. s }) return vim.inspect(api.nvim_get_commands({}).Xw) end,
  del_cmd = function(s) api.nvim_create_user_command('Xd', 'echo 1', {}) api.nvim_del_user_command('Xd' .. s) return fn.exists(':Xd') end,
  del_buf_cmd = function(s) api.nvim_buf_create_user_command(0, 'Xd', 'echo 1', {}) api.nvim_buf_del_user_command(0, 'Xd' .. s) return fn.exists(':Xd') end,
  augroup = function(s) local id = api.nvim_create_augroup('G' .. s, {}) return { fn.exists('#G'), fn.exists('#Ga') } end,
  del_augroup = function(s) api.nvim_create_augroup('H', {}) api.nvim_del_augroup_by_name('H' .. s) return fn.exists('#H') end,
  autocmd = function(s) api.nvim_create_augroup('J', {}) local id = api.nvim_create_autocmd('User' .. s, { group = 'J', pattern = 'P' .. s, command = 'let g:j = 1' .. s, desc = 'de' .. s }) local r = api.nvim_get_autocmds({ group = 'J' }) for _, x in ipairs(r) do x.id = nil x.group = nil end return r end,
  autocmd2 = function(s) api.nvim_create_augroup('K', {}) api.nvim_create_autocmd({ 'User' }, { group = 'K', pattern = { 'P' .. s, 'Q' }, callback = function(a) vim.g.kd = a end, desc = 'de' .. s }) api.nvim_exec_autocmds('User', { pattern = 'P' .. s, data = s, group = 'K' }) local r = vim.g.kd r.id = nil r.group = nil return r end,
  exec_autocmds = function(s) return api.nvim_exec_autocmds('User' .. s, { pattern = 'x' }) end,
  clear_autocmds = function(s) return api.nvim_clear_autocmds({ event = 'User', group = 'J', pattern = 'P' .. s }) end,
  get_autocmds = function(s) return #api.nvim_get_autocmds({ event = 'User', pattern = 'P' .. s }) end,
  extmark = function(s) api.nvim_buf_set_extmark(0, ns, 0, 0, { id = 1, virt_text = { { 'v' .. s, 'Normal' } }, sign_text = 's' .. s, conceal = 'c' .. s, url = 'u' .. s, virt_lines = { { { 'l' .. s, 'Normal' } } } }) return api.nvim_buf_get_extmark_by_id(0, ns, 1, { details = true }) end,
  extmark_vt = function(s) api.nvim_buf_set_extmark(0, ns, 0, 0, { id = 1, virt_text = { { s, 'Normal' }, { 'v' .. s } }, virt_lines = { { { s } } } }) return api.nvim_buf_get_extmark_by_id(0, ns, 1, { details = true }) end,
  extmark_sign = function(s) api.nvim_buf_set_extmark(0, ns, 0, 0, { id = 1, sign_text = s }) return api.nvim_buf_get_extmark_by_id(0, ns, 1, { details = true }) end,
  extmark_url = function(s) api.nvim_buf_set_extmark(0, ns, 0, 0, { id = 1, end_col = 1, url = 'http' .. s }) return api.nvim_buf_get_extmark_by_id(0, ns, 1, { details = true }) end,
  extmark_conceal = function(s) api.nvim_buf_set_extmark(0, ns, 0, 0, { id = 1, end_col = 1, conceal = s }) return api.nvim_buf_get_extmark_by_id(0, ns, 1, { details = true }) end,
  extmark_pos = function(s) return api.nvim_buf_set_extmark(0, ns, 0, 0, { id = 1, virt_text = { { 'x' } }, virt_text_pos = 'eol' .. s, hl_mode = 'blend' .. s }) end,
  extmark_over = function(s) return api.nvim_buf_set_extmark(0, ns, 0, 0, { id = 1, virt_lines = { { { 'x' } } }, virt_lines_overflow = 'scroll' .. s }) end,
  extmarks_type = function(s) return api.nvim_buf_get_extmarks(0, ns, 0, -1, { type = 'virt_text' .. s }) end,
  virtual_text = function(s) api.nvim_buf_set_virtual_text(0, ns, 0, { { 'v' .. s, 'Normal' } }, {}) return api.nvim_buf_get_extmarks(0, ns, 0, -1, { details = true }) end,
  add_highlight = function(s) return api.nvim_buf_add_highlight(0, ns, 'Normal' .. s, 0, 0, 1) end,
  namespace = function(s) local a, b = api.nvim_create_namespace('N' .. s), api.nvim_create_namespace('N' .. s) local l = {} for k in pairs(api.nvim_get_namespaces()) do if k:sub(1, 1) == 'N' then l[#l + 1] = k end end table.sort(l) return { a == b, l } end,
  hl_by_name = function(s) return api.nvim_get_hl_by_name('Normal' .. s, true) end,
  set_hl = function(s) api.nvim_set_hl(0, 'Zq', { fg = 'red' .. s }) return api.nvim_get_hl(0, { name = 'Zq' }) end,
  set_hl_font = function(s) api.nvim_set_hl(0, 'Zq', { fg = 'red', cterm = { bold = true }, ctermfg = 'red' .. s }) return api.nvim_get_hl(0, { name = 'Zq' }) end,
  statusline = function(s) return api.nvim_eval_statusline('x%#Normal#' .. s .. 'y', { highlights = true }) end,
  statusline_fill = function(s) return api.nvim_eval_statusline('x%=y', { fillchar = '-' .. s, maxwidth = 10 }) end,
  statusline_fill2 = function(s) return api.nvim_eval_statusline('x%=y', { fillchar = s, maxwidth = 10 }) end,
  set_mark = function(s) return api.nvim_buf_set_mark(0, 'a' .. s, 1, 0, {}) end,
  del_mark = function(s) return api.nvim_buf_del_mark(0, 'a' .. s) end,
  get_mark = function(s) return api.nvim_buf_get_mark(0, 'a' .. s) end,
  gmark = function(s) return api.nvim_get_mark('A' .. s, {}) end,
  del_gmark = function(s) return api.nvim_del_mark('A' .. s) end,
  open_win = function(s) local w = api.nvim_open_win(0, false, { relative = 'editor', row = 1, col = 1, width = 8, height = 2, border = 'single', title = 't' .. s, footer = { { 'f' .. s, 'Normal' } } }) local c = api.nvim_win_get_config(w) api.nvim_win_close(w, true) return { c.title, c.footer } end,
  open_win_b = function(s) local w = api.nvim_open_win(0, false, { relative = 'editor', row = 1, col = 1, width = 8, height = 2, border = { 'a' .. s, 'b', s, 'd' } }) local c = api.nvim_win_get_config(w) api.nvim_win_close(w, true) return c.border end,
  open_win_style = function(s) return api.nvim_open_win(0, false, { relative = 'editor', row = 1, col = 1, width = 8, height = 2, style = 'minimal' .. s }) end,
  open_win_anchor = function(s) return api.nvim_open_win(0, false, { relative = 'editor', row = 1, col = 1, width = 8, height = 2, anchor = 'NW' .. s }) end,
  open_win_tpos = function(s) return api.nvim_open_win(0, false, { relative = 'editor', row = 1, col = 1, width = 8, height = 2, border = 'single', title = 'x', title_pos = 'left' .. s }) end,
  open_win_split = function(s) return api.nvim_open_win(0, false, { split = 'left' .. s, win = 0 }) end,
  open_win_rel = function(s) return api.nvim_open_win(0, false, { relative = 'editor' .. s, row = 1, col = 1, width = 8, height = 2 }) end,
  open_win_border = function(s) local w = api.nvim_open_win(0, false, { relative = 'editor', row = 1, col = 1, width = 8, height = 2, border = 'single' .. s }) local c = api.nvim_win_get_config(w) api.nvim_win_close(w, true) return c end,
  open_win_shadow = function(s) local w = api.nvim_open_win(0, false, { relative = 'editor', row = 1, col = 1, width = 8, height = 2, border = 'shadow' .. s }) local c = api.nvim_win_get_config(w) api.nvim_win_close(w, true) return c end,
  set_context = function(s) return api.nvim_load_context({ regs = { s }, gvars = { s, { 'ctx' .. s, s } } }) end,
  get_context = function(s) return #api.nvim_get_context({ types = { 'regs' .. s } }).regs end,
  complete_set = function(s) return api.nvim__complete_set(0, { info = 'x' .. s }) end,
  parse_expression = function(s) return api.nvim_parse_expression('1+' .. s, 'm', true) end,
  parse_expression_f = function(s) return api.nvim_parse_expression('1', 'm' .. s, true) end,
  parse_expression_s = function(s) return api.nvim_parse_expression('"x' .. s .. '"', 'm', true) end,
  unpack_ = function(s) return api.nvim__unpack('\163' .. (s .. 'xyz'):sub(1, 3)) end,
  id = function(s) return api.nvim__id({ s, { ['k' .. s] = s } }) end,
  get_keymap = function(s) return #api.nvim_get_keymap('n' .. s) end,
  buf_get_keymap = function(s) return #api.nvim_buf_get_keymap(0, 'n' .. s) end,
  keymap_mode = function(s) api.nvim_set_keymap('n' .. s, 'zq', 'x', {}) return fn.maparg('zq', 'n') end,
  keymap_desc = function(s) api.nvim_set_keymap('n', 'zq', 'x', { desc = 'd' .. s }) return fn.maparg('zq', 'n', false, true).desc end,
  ns_set = function(s) return api.nvim__ns_get(ns) end,
  color_opt = function(s) vim.o.titlestring = s return vim.o.titlestring end,
  lua_schar = function(s) return vim.str_utfindex('é' .. s .. 'é', 'utf-16') end,
  -- over RPC: the arguments and the answer are msgpack
  rpc_lua = function(s) return { rpc('nvim_exec_lua', 'return {#(...), ...}', { s }), rpc('nvim_exec_lua', 'return "x' .. s .. '", 2', {}) } end,
  rpc_lua_err = function(s) return rpc('nvim_exec_lua', 'error("x' .. s .. '")', {}) end,
  rpc_lua_syntax = function(s) return rpc('nvim_exec_lua', 'x x' .. s, {}) end,
  rpc_method = function(s) return rpc('nvim_get_mode' .. s) end,
  rpc_function = function(s) return rpc('len' .. s, 'abc') end,
  rpc_lines = function(s) rpc('nvim_buf_set_lines', 0, 0, -1, true, { s, s }) return rpc('nvim_buf_get_lines', 0, 0, -1, true) end,
  rpc_atomic = function(s) return rpc('nvim_call_atomic', { { 'nvim_exec_lua', { 'return ...', { s } } }, { 'nvim_eval' .. s, { '1' } }, { 'nvim_eval', { '1' } } }) end,
  rpc_client = function(s) rpc('nvim_set_client_info', 'n' .. s, { major = 1, prerelease = s }, 'remote' .. s, { ['m' .. s] = { async = true } }, { ['w' .. s] = s }) local r = rpc('nvim_get_chan_info', 0) return r.client end,
  rpc_paste = function(s) rpc('nvim_buf_set_lines', 0, 0, -1, true, {}) rpc('nvim_paste', s .. 'q\n' .. s, true, -1) return rpc('nvim_buf_get_lines', 0, 0, -1, true) end,
  rpc_input = function(s) rpc('nvim_buf_set_lines', 0, 0, -1, true, {}) return { rpc('nvim_input', 'i' .. s .. 'z<Esc>'), rpc('nvim_get_mode').mode, rpc('nvim_buf_get_lines', 0, 0, -1, true) } end,
  rpc_ui = function(s) return rpc('nvim_ui_attach', 40, 10, { rgb = true, term_name = 'x' .. s, ['ext_' .. s] = true }) end,
  rpc_ui_option = function(s) pcall(rpc, 'nvim_ui_attach', 40, 10, {}) local ok, e = pcall(rpc, 'nvim_ui_set_option', 'term_name' .. s, 'xterm' .. s) return { ok, e, rpc('nvim_list_uis')[1].term_name, rpc('nvim_ui_detach') } end,
  rpc_ui_event = function(s) pcall(rpc, 'nvim_ui_attach', 40, 10, {}) local ok, e = pcall(rpc, 'nvim_ui_term_event', 'termresponse', '\27[' .. s) local r = rpc('nvim_get_vvar', 'termresponse') rpc('nvim_ui_detach') return { ok, e, r } end,
  rpc_ui_event_name = function(s) pcall(rpc, 'nvim_ui_attach', 40, 10, {}) local ok, e = pcall(rpc, 'nvim_ui_term_event', 'termresponse' .. s, 'x') rpc('nvim_ui_detach') return { ok, e } end,
  rpc_notify = function(s) vim.g.got = nil _G.got = function(x) vim.g.got = x end rpc('nvim_exec_lua', 'vim.rpcnotify(1, "nvim_exec_lua", "got(...)", { ... })', { s }) vim.wait(2000, function() return vim.g.got ~= nil end, 5) return vim.g.got end,
  -- a channel gets the whole text
  send_job = function(s) return cat({}, s) end,
  send_pty = function(s) return cat({ pty = true }, s) end,
  send_chansend = function(s) return cat({}, s, fn.chansend) end,
  send_chansend_list = function(s) return cat({}, { (s:gsub('%z', '\n')), 'y' }, fn.chansend) end,
  send_socket = function(s)
    local got, server = '', vim.uv.new_pipe()
    server:bind('./s') server:listen(1, function() local c = vim.uv.new_pipe() server:accept(c) c:read_start(function(_, d) got = got .. (d or '') end) end)
    local channel = fn.sockconnect('pipe', './s')
    api.nvim_chan_send(channel, s .. 'x' .. s) vim.wait(2000, function() return #got >= 2 * #s + 1 end, 5)
    fn.chanclose(channel) server:close() return got
  end,
  send_terminal = function(s)
    local got = {} local channel = api.nvim_open_term(0, { on_input = function(_, _, _, d) got[#got + 1] = d end })
    api.nvim_chan_send(channel, 'x' .. s .. 'y\r\nz\27[c' .. s) vim.wait(30, function() end, 5) return { lines(), got }
  end,
  send_terminal_input = function(s)
    local got = {} vim.cmd('enew!') local channel = api.nvim_open_term(0, { on_input = function(_, _, _, d) got[#got + 1] = d end })
    api.nvim_paste(s .. 'x', true, -1) api.nvim_put({ s }, 'c', true, true) return got
  end,
  open_term_buffer = function(s) api.nvim_buf_set_lines(0, 0, -1, true, { 'x' .. s .. 'y' }) api.nvim_open_term(0, {}) vim.wait(30, function() end, 5) return lines() end,
  -- builtins
  f_chansend = function(s) return fn.chansend(0, s) end,
  f_writefile = function(s) fn.writefile('x' .. s, 'wf') return fn.readblob('wf') end,
  f_writeblob = function(s) fn.writefile(s, 'wf') local h = io.open('wf', 'rb') local r = h:read('*a') h:close() return r end,
  f_writelist = function(s) fn.writefile({ (s:gsub('%z', '\n')), 'x' }, 'wf', 'b') local h = io.open('wf', 'rb') local r = h:read('*a') h:close() return { r, fn.readfile('wf') } end,
  f_system = function(s) return { fn.systemlist({ 'cat' }, { (s:gsub('%z', '\n')), 'x' }), fn.system({ 'cat' }, { (s:gsub('%z', '\n')), 'x' }), vim.system({ 'cat' }, { stdin = s }):wait().stdout, fn.system({ 'printf', 'a\\0b' }), fn.systemlist({ 'printf', 'a\\0b' }) } end,
  f_setreg = function(s) fn.setreg('a', { (s:gsub('%z', '\n')), 'x' }) return { fn.getreg('a', 1, true), fn.getreg('a'), fn.getreginfo('a') } end,
  f_setreg2 = function(s) fn.setreg('a', s) return { fn.getreg('a', 1, true), fn.getreg('a') } end,
  f_json = function(s) return { fn.json_encode(s), fn.json_encode({ s }), fn.json_decode('"x\\u0000y"') } end,
  f_msgpack = function(s) local d = fn.msgpackdump({ s, { s } }) return { d, fn.msgpackparse(d), fn.msgpackdump({ s }, 'B') } end,
  f_blob = function(s) return { fn.blob2list(s), fn.len(s), fn.string(s), fn.list2blob(fn.blob2list(s)) } end,
  f_sha = function(s) return fn.sha256(s) end,
  f_base64 = function(s) return { vim.base64.encode(s), vim.base64.decode(vim.base64.encode(s)) } end,
  f_setline = function(s) fn.setline(1, s) return lines() end,
  f_append = function(s) fn.append(1, { s }) return lines() end,
  f_setline2 = function(s) fn.setline(1, (s:gsub('%z', '\n'))) return lines() end,
  f_strlen = function(s) return fn.strlen(s) end,
  f_echo = function(s) return out('echo ' .. fn.string(s)) end,
  f_stdpath = function(s) return fn.byteidx(s, 1) end,
  f_match = function(s) return fn.match(s, 'b') end,
  f_sign = function(s) return fn.sign_define('S' .. s, { text = 'x' }) end,
  f_iconv = function(s) return { vim.iconv(s, 'utf-8', 'utf-16le'), vim.iconv(s, 'latin1', 'utf-8') } end,
  l_regex = function(s) return { vim.regex('b'):match_str(s) } end,
  l_regex2 = function(s) return { vim.regex('a' .. s):match_str('xaa') } end,
  l_diff = function(s) return vim.text.diff('x' .. s .. '\n', 'y' .. s .. '\n') end,
  l_spell = function(s) return vim.spell.check('zzqq' .. s) end,
  l_print = function(s) print(s, 'x' .. s) return out('messages') end,
  l_schedule_notify = function(s) vim.notify(s) return out('messages') end,
  l_mpack = function(s) return vim.mpack.decode(vim.mpack.encode({ s })) end,
  l_json = function(s) return { vim.json.encode({ s }), vim.json.decode(vim.json.encode({ s })) } end,
  l_stricmp = function(s) return { vim.stricmp(s, 'a'), vim.stricmp(s, s .. 'x'), vim.stricmp('A\0B', 'a\0b') } end,
  l_utf = function(s) return { vim.str_utfindex(s, 'utf-16'), vim.str_byteindex(s, 'utf-16', 1), vim.str_utf_pos(s), vim.str_utf_start(s, 1), vim.str_utf_end(s, 1) } end,
}
-- what is typed over RPC ends at a NUL: the rest of that read is dropped
local function typed(keys)
  local editor = fn.jobstart({ vim.v.progpath, '--embed', '--headless', '-n', '-i', 'NONE', '--clean' }, { rpc = true })
  local got = { vim.rpcrequest(editor, 'nvim_input', keys) }
  vim.wait(60, function() end, 5)
  for round = 1, 2 do
    got[#got + 1] = vim.rpcrequest(editor, 'nvim_get_mode').mode
    got[#got + 1] = vim.rpcrequest(editor, 'nvim_buf_get_lines', 0, 0, -1, true)
    if round == 1 then vim.rpcrequest(editor, 'nvim_input', 'QQ') vim.wait(60, function() end, 5) end
  end
  fn.jobstop(editor)
  return got
end
local names = vim.tbl_keys(rows) table.sort(names)
for _, name in ipairs(names) do
  for _, s in ipairs(texts) do
    reset() vim.cmd('messages clear')
    P({ name, s }, rows[name], s)
  end
end
for _, keys in ipairs({ 'ia\0bz', 'i\0a', 'iab\0', 'i\0', 'ix<Esc>a\0y', '\0ix', 'ia\0<Esc>', 'ia<Nul>b' }) do P({ 'typed', keys }, typed, keys) end
fn.jobstop(child) W('done') f:close() vim.cmd('qa!')
"""
# Names (#734: nvim takes "\0" for the empty name) and lines of messages (#735: a last line that
# begins with a NUL is not shown). Where the script skips texts with a NUL ("%z"), nvim itself hangs.
NAMES = r"""
-- names and lines that begin with, are, or hold a NUL, through everything that makes a name of a text
local a, f = vim.api, io.open(vim.env.OUT,'w')
local function P(n, ...) f:write(n, ' ', (vim.inspect({...}, {newline=' ', indent=''}):gsub('0x%x+','PTR')), '\n') f:flush() end
local names = { '\0', '\0a', '\0b', 'a\0', 'a\0b', 'q\0r', '' }
local function T(n, f) for _, k in ipairs(names) do for r = 1, 2 do P(n .. ' ' .. k:gsub('\0','@') .. r, pcall(f, k, r)) end end end
for _, s in ipairs{'','buf_','win_','tabpage_'} do
  local function c(f, k, ...) if s=='' then return a['nvim_'..f..'_var'](k, ...) end return a['nvim_'..s..f..'_var'](0, k, ...) end
  for _, k in ipairs{'\0','\0a','','a\0','v\0w'} do
    local n = s .. k:gsub('\0','@')
    P(n, pcall(c,'get',k)) P(n, pcall(c,'set',k,1)) P(n, pcall(c,'get',k)) if k:sub(1,1)=='\0' then P(n, pcall(c,'set',k,2)) P(n, pcall(c,'get',k)) end P(n, pcall(c,'del',k)) P(n, pcall(c,'get',k)) P(n, pcall(c,'del',k))
  end
end
T('g[]', function(k) vim.g[k]=5 return vim.g[k] end)
T('vvar', function(k) return a.nvim_get_vvar(k) end) T('setvvar', function(k) a.nvim_set_vvar(k, 1) end)
T('opt', function(k) return a.nvim_get_option_value(k, {}) end) T('setopt', function(k) a.nvim_set_option_value(k, 1, {}) end) T('optinfo', function(k) return a.nvim_get_option_info2(k, {}) end)
T('aug', function(k) return a.nvim_create_augroup(k, {clear=false}) end) T('delaug', function(k) return a.nvim_del_augroup_by_name(k) end)
T('getau', function(k) return a.nvim_get_autocmds({group=k}) end) T('getauev', function(k) return a.nvim_get_autocmds({event=k}) end) T('au', function(k) a.nvim_create_autocmd('User',{pattern=k,command='x',group=a.nvim_create_augroup('z',{})}) return a.nvim_get_autocmds({group='z'}) end)
T('ns', function(k) return a.nvim_create_namespace(k) end) P('nss', a.nvim_get_namespaces())
T('hl', function(k) a.nvim_set_hl(0, k, {bold=true}) return a.nvim_get_hl(0,{name=k}), a.nvim_get_hl_id_by_name(k)>0 end)
T('sign', function(k) return vim.fn.sign_define(k,{text='x'}), vim.fn.sign_getdefined(k) end) P('signs', vim.fn.sign_getdefined())
T('undef', function(k) return vim.fn.sign_undefine(k) end) T('place', function(k) return vim.fn.sign_place(1,k,'x',1,{lnum=1}) end)
T('usercmd', function(k) a.nvim_create_user_command(k, 'x', {}) end) T('delcmd', function(k) a.nvim_del_user_command(k) end)
T('map', function(k) if k:find('%z') then return end a.nvim_set_keymap('n', k, 'x', {}) return a.nvim_get_keymap('n') end) T('delmap', function(k) if k:find('%z') then return end a.nvim_del_keymap('n', k) end) T('maprhs', function(k) if k:find('%z') then return end a.nvim_set_keymap('n', 'Q', k, {}) return vim.fn.maparg('Q') end)
T('dict', function(k) return vim.fn.len({[k]=1, x=2}), vim.fn.keys({[k]=1}), vim.fn.extend({[k]=1},{[k]=2}) end)
T('haskey', function(k) return vim.fn.has_key({[k]=1}, k) end) T('dget', function(k) return vim.fn.get({[k]=3}, k, 'none') end) T('fn', function(k) return vim.fn[k]() end) T('callf', function(k) return a.nvim_call_function(k, {}) end) T('exists', function(k) return vim.fn.exists(k) end)
T('mark', function(k) return a.nvim_buf_set_mark(0,k,1,0,{}) end) T('getmark', function(k) return a.nvim_buf_get_mark(0,k) end) T('delmark', function(k) return a.nvim_buf_del_mark(0,k) end)
T('setreg', function(k) return vim.fn.setreg(k,'x'), vim.fn.getreg(k) end) T('put', function(k) a.nvim_put({k}, k, true, true) end)
T('color', function(k) return a.nvim_get_color_by_name(k) end) T('bufname', function(k) a.nvim_buf_set_name(0,k) return vim.fn.fnamemodify(a.nvim_buf_get_name(0),':t') end)
T('rtf', function(k) return #a.nvim_get_runtime_file(k,false) end) T('hlns', function(k) return a.nvim_eval_statusline(k,{highlights=true}) end)
T('dir', function(k) a.nvim_set_current_dir(k) end) T('parsecmd', function(k) return a.nvim_parse_cmd(k,{}) end) T('cmd', function(k) return a.nvim_cmd({cmd=k},{}) end) T('exec', function(k) return a.nvim_exec2('echo 1'..k..'2',{output=true}) end)
T('keys', function(k) if k:find('%z') then return end return a.nvim_replace_termcodes(k,true,true,true) end) T('width', function(k) return a.nvim_strwidth(k) end)
local lines = { '\0', 'foo\n\0x', 'a\0b', 'foo\n\0', '\n', 'x\n', '\n\0', 'a\t\0b\nc', 'a\r\0', '\7\0x', '\0\nx', 'x\n\0\ny', '' }
for i, x in ipairs(lines) do
  for _, h in ipairs{true,false} do
    vim.cmd'messages clear' local n = 'line' .. i .. tostring(h)
    P(n..'echo', pcall(a.nvim_echo, {{x}}, h, {})) P(n, vim.fn.execute('messages'))
    P(n..'2', pcall(a.nvim_echo, {{x},{x}}, h, {})) P(n, vim.fn.execute('messages'))
    P(n..'exe', (function() _G.X=x return vim.fn.execute('lua vim.api.nvim_echo({{X}},false,{})') end)())
    P(n..'err', pcall(a.nvim_echo, {{x}}, h, {err=true})) P(n, vim.fn.execute('messages'))
  end
  vim.cmd'messages clear' _G.X=x P('print'..i, vim.fn.execute('lua print(X)'), vim.fn.execute('lua print(X,X)'), a.nvim_exec2('lua print(X)',{output=true})) print(x) vim.notify(x) vim.notify(x, 4) a.nvim_out_write(x) a.nvim_err_write(x) a.nvim_err_writeln(x) P('msgs', vim.fn.execute('messages'))
end
f:write('done\n') f:close() vim.cmd'qa!'
"""


def run(binary: Path, text: str) -> list[str]:
    with tempfile.TemporaryDirectory() as directory:
        script, out = Path(directory, "t.lua"), Path(directory, "out")
        script.write_text(text)
        try:
            subprocess.run(
                [binary, "--headless", "-n", "-i", "NONE", "--clean", "-S", str(script)],
                env=editor_env(binary, directory, OUT=str(out)), cwd=directory, stdin=subprocess.DEVNULL, capture_output=True, timeout=60,
            )
        except subprocess.TimeoutExpired:
            print(f"{binary} hangs")
        lines = re.sub(r"/\S*/t\.lua", "t.lua", out.read_text(errors="replace") if out.exists() else "").splitlines()
        if lines[-1:] != ["done"]:
            sys.exit(f"FAIL: {binary} stopped after {lines[-1:]}")
        return lines


def main() -> int:
    ours, nvim = ([line for text in (SCRIPT, NAMES) for line in run(binary, text)] for binary in (Path(sys.argv[1]).resolve(), ORACLE))
    different = [(a, b) for a, b in zip(ours, nvim) if a != b]
    for a, b in different[:20]:
        print(f"rvim: {a[:300]}\nnvim: {b[:300]}")
    failed = bool(different) or len(ours) != len(nvim)
    print(f"FAIL: {len(different)} lines differ" if failed else f"PASS: {len(ours)} lines")
    return failed


if __name__ == "__main__":
    sys.exit(main())
