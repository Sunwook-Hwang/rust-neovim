#!/usr/bin/env python3
"""Every buffer, window, tab page, extmark, autocommand, Vimscript, window configuration and
deprecated API function gives the result and the error text of nvim 0.12.6 for right, wrong and
edge arguments, from Lua and over RPC, and leaves the same lines, marks and windows behind."""

from __future__ import annotations

import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env  # noqa: F401  run() starts the editors with it
from api_value_copy_parity import ORACLE, resolve_binary, run
from defaults_harness import merged_runtime

PROBE = r"""
local out = {}
vim.o.swapfile = false
local function show(v) return vim.inspect(v, { newline = ' ', indent = '' }) end
local child = vim.fn.jobstart({ vim.v.progpath, '--clean', '-n', '-i', 'NONE', '--headless', '--embed' }, { rpc = true })
vim.rpcrequest(child, 'nvim_set_option_value', 'swapfile', false, {})
local function call(name, ...)
  local what = name .. ' ' .. show({ ... }):sub(1, 160)
  local lua = vim.api[name] and show({ pcall(vim.api[name], ...) }) or 'not in vim.api'
  out[#out + 1] = 'lua ' .. what .. ' => ' .. lua
  out[#out + 1] = 'rpc ' .. what .. ' => ' .. show({ pcall(vim.rpcrequest, child, name, ...) })
end
local function state()
  for _, run in ipairs({ vim.api.nvim_exec_lua, function(...) return vim.rpcrequest(child, 'nvim_exec_lua', ...) end }) do
    out[#out + 1] = 'state => ' .. show(run([[
      local r = {}
      for _, b in ipairs(vim.api.nvim_list_bufs()) do
        r[#r + 1] = { b, vim.api.nvim_buf_is_loaded(b), vim.api.nvim_buf_get_lines(b, 0, -1, false), vim.api.nvim_buf_get_name(b):match('[^/]*$'),
          vim.api.nvim_buf_get_extmarks(b, -1, 0, -1, {}) }
      end
      for _, w in ipairs(vim.api.nvim_list_wins()) do
        r[#r + 1] = { w, vim.api.nvim_win_get_buf(w), vim.api.nvim_win_get_cursor(w), vim.api.nvim_win_get_width(w), vim.api.nvim_win_get_height(w) }
      end
      return r]], {}))
  end
end
local E = vim.empty_dict()
local handles = { 0, 1, -1, 99, 'x', vim.NIL }
local lines = { 'one', '한글 two', '', 'a\0b', ('w'):rep(300) }
-- buffers
for _, b in ipairs(handles) do
  call('nvim_buf_set_lines', b, 0, -1, true, lines)
  for _, r in ipairs({ { 0, -1, true }, { 1, 3, true }, { -3, -1, false }, { 2, 1, false }, { 3, 99, true }, { 3, 99, false }, { 9, 9, true }, { 0, 0, true } }) do
    call('nvim_buf_get_lines', b, r[1], r[2], r[3])
  end
  for _, r in ipairs({ { 0, 0, 0, 3 }, { 0, 1, 2, 0 }, { 1, 3, 1, -1 }, { 0, 0, -1, -1 }, { 2, 0, 1, 0 }, { 0, 9, 0, 9 }, { 1, 2, 1, 1 }, { 9, 0, 9, 0 }, { 0, -2, 4, 5 } }) do
    call('nvim_buf_get_text', b, r[1], r[2], r[3], r[4], {})
  end
  for _, r in ipairs({ { 0, 1, 0, 2, { 'X' } }, { 0, 1, 1, 0, { 'Y', '', 'Z\0' } }, { 9, 0, 9, 0, { 'n' } }, { 1, 0, 0, 0, { 'n' } }, { 0, 0, 0, 0, {} }, { 0, 0, 0, 0, { 'a\nb' } }, { 0, 0, 0, 99, { '' } } }) do
    call('nvim_buf_set_text', b, r[1], r[2], r[3], r[4], r[5])
  end
  call('nvim_buf_set_lines', b, 1, 2, true, { 'a\nb' })
  call('nvim_buf_set_lines', b, 1, 2, true, { 7 })
  call('nvim_buf_set_lines', b, 3, 2, true, {})
  call('nvim_buf_line_count', b)
  call('nvim_buf_get_changedtick', b)
  for _, i in ipairs({ 0, 1, 5, -1, 99 }) do call('nvim_buf_get_offset', b, i) end
  for _, n in ipairs({ 'v', '', 'a\0b' }) do
    call('nvim_buf_set_var', b, n, { 1, { k = 'v' } })
    call('nvim_buf_get_var', b, n)
    call('nvim_buf_del_var', b, n)
    call('nvim_buf_del_var', b, n)
  end
  call('nvim_buf_get_var', b, 'changedtick')
  call('nvim_buf_set_var', b, 'changedtick', 1)
  for _, m in ipairs({ 'n', 'i', '', 'zz' }) do
    call('nvim_buf_set_keymap', b, m, 'gx', 'dd', { silent = true, desc = 'd' })
    call('nvim_buf_get_keymap', b, m)
    call('nvim_buf_del_keymap', b, m, 'gx')
    call('nvim_buf_del_keymap', b, m, 'gx')
  end
  call('nvim_buf_set_keymap', b, 'n', '', 'x', {})
  call('nvim_buf_set_keymap', b, 'n', 'a', 'x', { nope = 1 })
  call('nvim_buf_is_loaded', b)
  call('nvim_buf_is_valid', b)
  for _, m in ipairs({ 'a', 'Z', '', 'ab', '!', '\0' }) do
    call('nvim_buf_set_mark', b, m, 2, 1, {})
    call('nvim_buf_set_mark', b, m, 99, 0, {})
    call('nvim_buf_get_mark', b, m)
    call('nvim_buf_del_mark', b, m)
  end
  call('nvim__buf_stats', b)
  call('nvim_buf_attach', b, false, {})
  call('nvim_buf_attach', b, false, { nope = 1 })
  call('nvim_buf_detach', b)
  call('nvim_buf_call', b, 1)
end
out[#out + 1] = 'buf_call => ' .. show({ pcall(vim.api.nvim_buf_call, 0, function() return 1, 2 end), pcall(vim.api.nvim_buf_call, 0, function() error('no') end) })
state()
call('nvim_buf_set_name', 0, 'named')
call('nvim_buf_set_name', 0, '')
call('nvim_create_buf', true, false)
call('nvim_buf_set_name', 2, 'named')
call('nvim_buf_get_name', 99)
for _, o in ipairs({ E, { force = true }, { unload = 1 }, { nope = 1 }, { unload = true } }) do call('nvim_buf_delete', 2, o) end
state()
-- extmarks and namespaces
for _, n in ipairs({ 'probe', '', 'probe' }) do call('nvim_create_namespace', n) end
call('nvim_buf_set_lines', 0, 0, -1, true, lines)
local lns, rns = vim.api.nvim_create_namespace('probe'), vim.rpcrequest(child, 'nvim_create_namespace', 'probe')
out[#out + 1] = 'same namespace => ' .. show(lns == rns)
for _, ns in ipairs({ lns, 0, -1, 9999 }) do
  for _, m in ipairs({ { 0, 1, E }, { 1, 0, { end_row = 2, end_col = 0, hl_group = 'Error' } }, { 1, 99, E }, { 99, 0, E }, { 0, 0, { id = 7, virt_text = { { 'v', 'Error' } } } },
    { 0, 0, { id = 0 } }, { 0, 0, { end_row = 0 , end_col = 99 } }, { 0, 0, { nope = 1 } }, { 0, 0, { virt_text = { { 1 } } } }, { 0, 0, { sign_text = 'abc' } }, { 1, 1, { id = 7, priority = -1 } } }) do
    call('nvim_buf_set_extmark', 0, ns, m[1], m[2], m[3])
  end
  for _, id in ipairs({ 1, 7, 99, -1 }) do
    call('nvim_buf_get_extmark_by_id', 0, ns, id, { details = true })
    call('nvim_buf_get_extmark_by_id', 0, ns, id, { details = 1, nope = 2 })
  end
  for _, r in ipairs({ { 0, -1 }, { -1, 0 }, { { 0, 0 }, { 1, 5 } }, { 1, { 2 } }, { 'x', 0 }, { 7, 7 }, { 99, -1 } }) do
    call('nvim_buf_get_extmarks', 0, ns, r[1], r[2], {})
    call('nvim_buf_get_extmarks', 0, ns, r[1], r[2], { limit = 1, details = true, overlap = true })
  end
  call('nvim_buf_del_extmark', 0, ns, 7)
  call('nvim_buf_del_extmark', 0, ns, 7)
  call('nvim_buf_clear_namespace', 0, ns, 0, 1)
  call('nvim_buf_clear_namespace', 0, ns, 5, -1)
  call('nvim_buf_clear_namespace', 99, ns, 0, -1)
  call('nvim_buf_add_highlight', 0, ns, 'Error', 0, 0, -1)
  call('nvim_buf_add_highlight', 0, ns, 'Error', 99, 0, -1)
  call('nvim_buf_clear_highlight', 0, ns, 0, 1)
  call('nvim_buf_set_virtual_text', 0, ns, 0, { { 'v', 'Error' } }, {})
  call('nvim_buf_set_virtual_text', 0, ns, 99, { { 1 } }, {})
end
state()
-- autocommands
call('nvim_create_augroup', 'G', E)
call('nvim_create_augroup', 'G', { clear = false })
call('nvim_create_augroup', '', { clear = 1 })
for _, a in ipairs({ { 'BufEnter', { pattern = '*.x', command = 'let g:a = 1', group = 'G' } }, { { 'User', 'BufLeave' }, { pattern = { 'P', 'Q' }, command = 'let g:b = 1', desc = 'd', once = true } },
  { 'Nope', { command = 'x' } }, { 'User', { pattern = 'P' } }, { 'User', { command = 'x', callback = 'y' } }, { 'User', { buffer = 1, pattern = '*', command = 'x' } }, { 'User', { group = 'none', command = 'x' } },
  { {}, { command = 'x' } }, { 'User', { buffer = 99, command = 'x' } }, { 1, E } }) do call('nvim_create_autocmd', a[1], a[2]) end
for _, o in ipairs({ { group = 'G' }, { event = 'User' }, { event = { 'BufEnter', 'User' }, pattern = '*.x' }, { group = 'none' }, { pattern = 1 }, { buffer = 99 }, { event = 'Nope' }, { nope = 1 } }) do
  call('nvim_get_autocmds', o)
  call('nvim_exec_autocmds', 'User', vim.tbl_extend('force', { modeline = false }, o))
  call('nvim_clear_autocmds', o)
end
for _, id in ipairs({ 99999, 0, -1, 'x' }) do call('nvim_del_autocmd', id); call('nvim_del_augroup_by_id', id); call('nvim_del_augroup_by_name', id) end
call('nvim_del_augroup_by_name', 'G')
-- Vimscript
for _, e in ipairs({ '1 + 1', '[1, {"a": "b"}]', '1 +', 'nope', '', '"a\0b"', 'function("len")', '1.5' }) do
  call('nvim_eval', e)
  call('nvim_command', 'let g:x = ' .. e)
  call('nvim_parse_expression', e, 'm', true)
end
call('nvim_parse_expression', '1', 'q', false)
for _, o in ipairs({ E, { output = true }, { output = 1 }, { nope = true } }) do
  call('nvim_exec2', 'echo 1\necho "한"', o)
  call('nvim_exec2', 'echo 1\nthrow "x"', o)
end
call('nvim_exec', 'echo 3', true)
call('nvim_command_output', 'echo 4')
call('nvim_command_output', 'nope')
call('nvim_call_function', 'len', { { 1, 2 } })
call('nvim_call_function', 'nope', {})
call('nvim_call_function', 'len', {})
call('nvim_call_dict_function', '{"f": {-> 1}}', 'f', {})
call('nvim_call_dict_function', { a = 1 }, 'a', {})
call('nvim_call_dict_function', 5, 'a', {})
call('nvim_execute_lua', 'return ...', { 1, 'x' })
call('nvim_execute_lua', 'error("e")', {})
-- windows and tab pages
call('nvim_command', 'vsplit')
local win = vim.api.nvim_get_current_win()
for _, w in ipairs({ 0, win, 1, -1, 'x' }) do
  for _, p in ipairs({ { 1, 0 }, { 2, 99 }, { 99, 0 }, { 1, -1 }, { 1 }, { 'x', 1 } }) do
    call('nvim_win_set_cursor', w, p)
    call('nvim_win_get_cursor', w)
  end
  for _, n in ipairs({ 10, 0, -1, 9999 }) do
    call('nvim_win_set_width', w, n); call('nvim_win_get_width', w)
    call('nvim_win_set_height', w, n); call('nvim_win_get_height', w)
  end
  call('nvim_win_set_var', w, 'v', { 1 }); call('nvim_win_get_var', w, 'v'); call('nvim_win_del_var', w, 'v'); call('nvim_win_get_var', w, 'v')
  call('nvim_win_get_position', w); call('nvim_win_get_tabpage', w); call('nvim_win_get_number', w); call('nvim_win_is_valid', w)
  call('nvim_win_get_config', w); call('nvim_win_set_config', w, { relative = 'editor' }); call('nvim_win_set_config', w, { nope = 1 }); call('nvim_win_set_config', w, { width = 0 })
  call('nvim_win_set_buf', w, 99); call('nvim_win_set_buf', w, 1); call('nvim_win_get_buf', w)
  call('nvim_win_text_height', w, {}); call('nvim_win_text_height', w, { start_row = 9999 }); call('nvim_win_text_height', w, { start_row = 1, end_row = 0 })
  call('nvim_win_set_hl_ns', w, lns); call('nvim_win_set_hl_ns', w, -2)
  call('nvim_win_call', w, 1)
end
for _, o in ipairs({ { relative = 'editor', row = 1, col = 1, width = 5, height = 2 }, { relative = 'editor', row = 1, col = 1, width = 0, height = 2 }, { relative = 'nope' }, E, { split = 'left' },
  { relative = 'cursor', row = 0, col = 0, width = 3, height = 1, border = 'rounded', title = 'T', footer = { { 'f', 'Error' } } }, { relative = 'win', win = 99, row = 0, col = 0, width = 1, height = 1 } }) do
  call('nvim_open_win', 0, false, o)
  call('nvim_open_win', 99, true, o)
end
state()
for _, t in ipairs({ 0, 1, 99, -1, 'x' }) do
  call('nvim_tabpage_list_wins', t); call('nvim_tabpage_set_var', t, 'v', 1); call('nvim_tabpage_get_var', t, 'v'); call('nvim_tabpage_del_var', t, 'v'); call('nvim_tabpage_del_var', t, 'v')
  call('nvim_tabpage_get_win', t); call('nvim_tabpage_set_win', t, 99); call('nvim_tabpage_get_number', t); call('nvim_tabpage_is_valid', t)
end
call('nvim_open_tabpage', 0, false, {}); call('nvim_open_tabpage', 99, false, {}); call('nvim_open_tabpage', 0, false, { nope = 1 }); call('nvim_list_tabpages')
-- old names
call('nvim_buf_get_number', 0); call('nvim_buf_get_number', 99)
for _, n in ipairs({ { 'nvim_get_hl_by_id', 1 }, { 'nvim_get_hl_by_id', 99999 }, { 'nvim_get_hl_by_name', 'Error' }, { 'nvim_get_hl_by_name', 'NoSuch' } }) do call(n[1], n[2], true); call(n[1], n[2], false) end
for _, n in ipairs({ 'tabstop', 'nope', '', 'scrolloff', 'statusline', 'background' }) do
  call('nvim_get_option_info', n); call('nvim_get_option', n); call('nvim_buf_get_option', 0, n); call('nvim_win_get_option', 0, n)
  call('nvim_set_option', n, 'x'); call('nvim_buf_set_option', 0, n, 3); call('nvim_win_set_option', 0, n, vim.NIL)
end
call('buffer_insert', 0, 1, { 'ins', 'a\0' }); call('buffer_insert', 0, 99, { 'x' }); call('buffer_insert', 0, -1, { 'last' })
for _, i in ipairs({ 0, 1, -1, 99 }) do
  call('buffer_get_line', 0, i); call('buffer_set_line', 0, i, 'set'); call('buffer_del_line', 0, i)
  call('buffer_get_line_slice', 0, i, -1, true, true); call('buffer_get_line_slice', 0, 0, i, false, false); call('buffer_set_line_slice', 0, i, i, true, false, { 's' })
end
for _, k in ipairs({ { 'buffer', 0 }, { 'window', 0 }, { 'tabpage', 0 }, { 'buffer', 99 } }) do
  call(k[1] .. '_set_var', k[2], 'old', 1); call(k[1] .. '_set_var', k[2], 'old', { 2 }); call(k[1] .. '_del_var', k[2], 'old'); call(k[1] .. '_del_var', k[2], 'old')
end
call('vim_set_var', 'old', 1); call('vim_del_var', 'old'); call('vim_del_var', 'old')
call('nvim_call_atomic', { { 'nvim_eval', { '1' } }, { 'nvim_eval', { 'nope' } }, { 'nvim_eval', { '2' } } })
call('nvim_call_atomic', { { 'nvim_nope', {} } }); call('nvim_call_atomic', { 1 }); call('nvim_call_atomic', { { 'nvim_eval' } }); call('nvim_call_atomic', { { 1, {} } }); call('nvim_call_atomic', { { 'nvim_eval', 1 } })
call('nvim_subscribe', 'x'); call('nvim_unsubscribe', 'x'); call('nvim_notify', 'text', 1, E); call('nvim_out_write', 'o\n'); call('nvim_err_write', 'e\n'); call('nvim_err_writeln', 'l')
state()
-- what the shared arena builders fill
for _, entry in ipairs(vim.api.nvim__runtime_inspect()) do
  -- the position depends on the length of the installation's path, and rvim has no lib directory
  if not entry.path:find('/lib/nvim$') then
    out[#out + 1] = 'runtime entry => ' .. show({ entry.path, entry.has_lua, entry.after, entry.pack_inserted, entry.pos_in_rtp > 0 })
  end
end
call('nvim__get_runtime', { 'syntax/c.vim', 'nofile', 'filetype.lua' }, true, {}); call('nvim__get_runtime', { 'lua/vim/shared.lua', 1 }, false, { is_lua = true })
io.stdout:write(table.concat(out, '\n'):gsub(vim.pesc(vim.env.VIMRUNTIME), 'RUNTIME'):gsub(vim.pesc(vim.fn.getcwd()), 'CWD'):gsub('0x%x+', 'ADDRESS') .. '\n')
"""


def main() -> int:
    binary = resolve_binary(sys.argv)
    assert ORACLE.is_file(), f"nvim 0.12.6 oracle not found: {ORACLE}"
    with tempfile.TemporaryDirectory(prefix="rvi-api-entries-") as tmp:
        base = Path(tmp).resolve()
        got = run(binary, base, merged_runtime(base), PROBE)
        want = run(ORACLE, base, None, PROBE)
    differ = [(g, w) for g, w in zip(got, want) if g != w]
    for g, w in differ[:10]:
        print(f"  rvi:  {g[:400]}\n  nvim: {w[:400]}")
    assert not differ and len(got) == len(want), f"{len(differ)} of {len(want)} lines differ"
    assert sum(" => " in line for line in want) > 1000, "the probe did not run to its end"
    print(f"api_entry_tables_parity: ok ({len(want)} lines match nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
