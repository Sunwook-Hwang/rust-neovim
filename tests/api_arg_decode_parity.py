#!/usr/bin/env python3
"""API functions decode their arguments like nvim 0.12.6, error texts included.

Every case calls one API function with good or bad arguments (wrong type, out of
range, unknown handle, unknown or conflicting dict key, nil) through three doors:
`vim.api` (Lua objects), Vimscript `call()` and `rpcrequest()` to an embedded
child (msgpack objects). The result or the error text must match the oracle.
A UI without `ext_linegrid` then gets the command line, block and wildmenu events,
whose arguments the editor decodes again to rewrite them for such a UI.

Usage: api_arg_decode_parity.py [rvi-binary]
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import msgpack

from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()

PROBE = r"""
local NIL, E = vim.NIL, vim.empty_dict()
local cases = {
  -- buffer lines and text
  {'nvim_buf_set_lines', 0, 0, -1, true, {'alpha beta', 'gamma', '', 'delta'}},
  {'nvim_buf_set_lines', 0, 0, 1, true, {1}},
  {'nvim_buf_set_lines', 0, 0, 1, true, {'a\nb'}},
  {'nvim_buf_set_lines', 0, 0, 1, true, 'x'},
  {'nvim_buf_set_lines', 0, 0, 99, true, {'x'}},
  {'nvim_buf_set_lines', 0, 1, 1, true, {}},
  {'nvim_buf_set_lines', 999, 0, 1, true, {'x'}},
  {'nvim_buf_set_lines', 'x', 0, 1, true, {'x'}},
  {'nvim_buf_set_text', 0, 0, 0, 0, 5, {'ALPHA'}},
  {'nvim_buf_set_text', 0, 0, 0, 1, 2, {'one', 'two', 'three'}},
  {'nvim_buf_set_text', 0, 0, 0, 0, 3, {}},
  {'nvim_buf_set_text', 0, 0, 0, 0, 0, {'x', 2}},
  {'nvim_buf_set_text', 0, 0, 99, 0, 99, {'x'}},
  {'nvim_buf_get_lines', 0, 0, -1, true},
  {'nvim_buf_get_text', 0, 0, 2, 0, 1, E},
  {'nvim_buf_set_mark', 0, 'a', 99, 0, E},
  {'nvim_buf_set_mark', 0, 'a', 1, 1, E},
  {'nvim_buf_set_mark', 0, 'ab', 1, 1, E},
  {'nvim_buf_del_mark', 0, 'z'},
  {'nvim_get_mark', 'a', E}, {'nvim_get_mark', 'AB', E}, {'nvim_get_mark', 'B', E},
  -- windows
  {'nvim_win_set_cursor', 0, {1, 1}}, {'nvim_win_set_cursor', 0, {1}},
  {'nvim_win_set_cursor', 0, {1, 'x'}}, {'nvim_win_set_cursor', 0, {1, 2, 3}},
  {'nvim_win_set_cursor', 0, {99, 0}}, {'nvim_win_set_cursor', 4242, {1, 0}},
  {'nvim_win_get_cursor', 0}, {'nvim_set_current_win', 77}, {'nvim_set_current_tabpage', 77},
  {'nvim_set_current_buf', 77}, {'nvim_set_current_buf', NIL},
  -- commands
  {'nvim_create_user_command', 'Good', 'let g:x = 1', E},
  {'nvim_create_user_command', 'lower', 'echo', E},
  {'nvim_create_user_command', 'Bad-', 'echo', E},
  {'nvim_create_user_command', 'Num', 7, E},
  {'nvim_create_user_command', 'Nargs', 'echo', {nargs = 7}},
  {'nvim_create_user_command', 'Nargs', 'echo', {nargs = 'x'}},
  {'nvim_create_user_command', 'Nargs', 'echo', {nargs = true}},
  {'nvim_create_user_command', 'Nargs', 'echo', {nargs = '*'}},
  {'nvim_create_user_command', 'Range', 'echo', {range = 'x'}},
  {'nvim_create_user_command', 'Range', 'echo', {range = {1}}},
  {'nvim_create_user_command', 'Range', 'echo', {range = '%'}},
  {'nvim_create_user_command', 'Range', 'echo', {range = true, count = 3}},
  {'nvim_create_user_command', 'Count', 'echo', {count = 'x'}},
  {'nvim_create_user_command', 'Count', 'echo', {count = 3}},
  {'nvim_create_user_command', 'Addr', 'echo', {addr = 7}},
  {'nvim_create_user_command', 'Addr', 'echo', {addr = 'nope'}},
  {'nvim_create_user_command', 'Addr', 'echo', {addr = 'buffers'}},
  {'nvim_create_user_command', 'Comp', 'echo', {nargs = 1, complete = 7}},
  {'nvim_create_user_command', 'Comp', 'echo', {nargs = 1, complete = 'nope'}},
  {'nvim_create_user_command', 'Comp', 'echo', {nargs = 1, complete = 'custom'}},
  {'nvim_create_user_command', 'Comp', 'echo', {nargs = 1, complete = 'customlist,Foo'}},
  {'nvim_create_user_command', 'Comp', 'echo', {complete = 'file'}},
  {'nvim_create_user_command', 'Prev', 'echo', {preview = 'x'}},
  {'nvim_create_user_command', 'Desc', 'echo', {desc = 7}},
  {'nvim_create_user_command', 'Key', 'echo', {nope = 7}},
  {'nvim_create_user_command', 'Good', 'echo', {force = false}},
  {'nvim_get_commands', E},
  {'nvim_cmd', {cmd = 'echo', args = {'"hi"'}}, {output = true}},
  {'nvim_cmd', {cmd = 'echo', args = {true}}, {output = true}},
  {'nvim_cmd', {cmd = 'echo', args = {12}}, {output = true}},
  {'nvim_cmd', {cmd = 'echo', args = {' '}}, E},
  {'nvim_cmd', {cmd = 'echo', args = {{1}}}, E},
  {'nvim_cmd', {cmd = 'echo', args = {1.5}}, E},
  {'nvim_cmd', {cmd = 'echo', args = 'x'}, E},
  {'nvim_cmd', {cmd = 'bnext', args = {1}}, E},
  {'nvim_cmd', {cmd = 'bnext', args = {'1'}}, E},
  {'nvim_cmd', {cmd = 'bnext', args = {-1}}, E},
  {'nvim_cmd', {cmd = 'print', range = {1, 2}}, {output = true}},
  {'nvim_cmd', {cmd = 'print', range = {1, 'x'}}, E},
  {'nvim_cmd', {cmd = 'print', range = {-1}}, E},
  {'nvim_cmd', {cmd = 'print', range = {1, 2, 3}}, E},
  {'nvim_cmd', {cmd = 'print', range = {9, 99}}, E},
  {'nvim_cmd', {cmd = 'normal', range = {1}, args = {'x'}, reg = 'a'}, E},
  {'nvim_cmd', {cmd = 'put', reg = 'ab'}, E},
  {'nvim_cmd', {cmd = 7}, E}, {'nvim_cmd', E, E}, {'nvim_cmd', {cmd = 'Nope'}, E},
  {'nvim_cmd', {cmd = 'echo', magic = {file = 'x'}}, E},
  -- a wrong ++ argument: its value ends the text that is shown, a name that is not known does not
  {'nvim_cmd', {cmd = 'edit', args = {'++ff=invalid name.txt'}}, E}, {'nvim_cmd', {cmd = 'edit', args = {'++bad=foo', 'name.txt'}}, E},
  {'nvim_cmd', {cmd = 'edit', args = {'++fileformat=a\\ b name.txt'}}, E}, {'nvim_cmd', {cmd = 'edit', args = {'++nope=1 name.txt'}}, E},
  {'nvim_cmd', {cmd = 'edit', args = {'++ff name.txt'}}, E}, {'nvim_cmd', {cmd = 'edit', args = {'++binaryx name.txt'}}, E},
  {'nvim_cmd', {cmd = 'edit', args = {'++edit ++bad=zz name.txt'}}, E}, {'nvim_cmd', {cmd = 'write', args = {'++ff= name.txt'}}, E},
  {'nvim_parse_cmd', '1,2print', E}, {'nvim_parse_cmd', 'NoSuch', E},
  -- autocommands
  {'nvim_create_augroup', 'Grp', E}, {'nvim_create_augroup', 'Grp', {clear = 'x'}},
  {'nvim_create_autocmd', 'User', {pattern = 'A,B', command = 'let g:y = 1', group = 'Grp'}},
  {'nvim_create_autocmd', {'BufEnter', 'BufLeave'}, {pattern = {'*.a', '*.{b,c}'}, command = 'echo'}},
  {'nvim_create_autocmd', 'Nope', {command = 'echo'}},
  {'nvim_create_autocmd', {'BufEnter', 'Nope'}, {command = 'echo'}},
  {'nvim_create_autocmd', {'BufEnter', 7}, {command = 'echo'}},
  {'nvim_create_autocmd', 7, {command = 'echo'}}, {'nvim_create_autocmd', {}, {command = 'echo'}},
  {'nvim_create_autocmd', 'User', E}, {'nvim_create_autocmd', 'User', {command = 7}},
  {'nvim_create_autocmd', 'User', {callback = 7}},
  {'nvim_create_autocmd', 'User', {callback = 'Foo', command = 'echo'}},
  {'nvim_create_autocmd', 'User', {callback = 'Foo'}},
  {'nvim_create_autocmd', 'User', {command = 'echo', pattern = 7}},
  {'nvim_create_autocmd', 'User', {command = 'echo', pattern = {'x', 7}}},
  {'nvim_create_autocmd', 'User', {command = 'echo', pattern = 'x', buffer = 0}},
  {'nvim_create_autocmd', 'User', {command = 'echo', buffer = 99}},
  {'nvim_create_autocmd', 'User', {command = 'echo', group = 'NoGrp'}},
  {'nvim_create_autocmd', 'User', {command = 'echo', group = 999}},
  {'nvim_create_autocmd', 'User', {command = 'echo', group = {}}},
  {'nvim_get_autocmds', {group = 'Grp'}}, {'nvim_get_autocmds', {group = 'NoGrp'}},
  {'nvim_get_autocmds', {group = -4}}, {'nvim_get_autocmds', {group = true}},
  {'nvim_get_autocmds', {event = 'Nope'}}, {'nvim_get_autocmds', {event = 7}},
  {'nvim_get_autocmds', {event = {'User', 7}}},
  {'nvim_get_autocmds', {event = {'User', 'BufEnter'}, pattern = {'A', '*.a'}}},
  {'nvim_get_autocmds', {event = 'User', pattern = {'A', 7}}},
  {'nvim_get_autocmds', {event = 'User', pattern = 7}},
  {'nvim_get_autocmds', {buffer = 99}}, {'nvim_get_autocmds', {buffer = {0, 'x'}}},
  {'nvim_get_autocmds', {buffer = 'x'}}, {'nvim_get_autocmds', {buffer = 0, pattern = 'x'}},
  {'nvim_exec_autocmds', 'User', {pattern = 'A', group = 'Grp'}},
  {'nvim_exec_autocmds', 'User', {pattern = {'A', 7}}}, {'nvim_exec_autocmds', 'Nope', E},
  {'nvim_exec_autocmds', 'User', {group = 'NoGrp'}}, {'nvim_exec_autocmds', 'User', {buffer = 'x'}},
  {'nvim_clear_autocmds', {event = 'Nope'}}, {'nvim_clear_autocmds', {event = 7}},
  {'nvim_clear_autocmds', {group = 'Grp', pattern = 'A'}}, {'nvim_get_autocmds', {group = 'Grp'}},
  {'nvim_clear_autocmds', {pattern = 'x', buffer = 0}},
  -- extmarks
  {'nvim_create_namespace', 'ns'},
  {'nvim_buf_set_extmark', 0, 1, 0, 0, {id = 5, virt_text = {{'v', 'Error'}, {'w'}}}},
  {'nvim_buf_set_extmark', 0, 1, 0, 0, {virt_text = {{'v', {'Error', 'Comment'}}}}},
  {'nvim_buf_set_extmark', 0, 1, 0, 0, {virt_text = {{'v', true}}}},
  {'nvim_buf_set_extmark', 0, 1, 0, 0, {virt_text = {{'v', {'Error', {}}}}}},
  {'nvim_buf_set_extmark', 0, 1, 0, 0, {virt_text = {'v'}}},
  {'nvim_buf_set_extmark', 0, 1, 0, 0, {virt_text = {{}}}},
  {'nvim_buf_set_extmark', 0, 1, 0, 0, {virt_text = {{7}}}},
  {'nvim_buf_set_extmark', 0, 1, 0, 0, {virt_text = {{'a', 'b', 'c'}}}},
  {'nvim_buf_set_extmark', 0, 1, 0, 0, {virt_lines = {{{'l', 'Error'}}, {}}}},
  {'nvim_buf_set_extmark', 0, 1, 0, 0, {virt_lines = {'l'}}},
  {'nvim_buf_set_extmark', 0, 1, 0, 0, {hl_group = {'Error', 'Comment'}, end_col = 2}},
  {'nvim_buf_set_extmark', 0, 1, 0, 0, {hl_group = {'Error', true}, end_col = 2}},
  {'nvim_buf_set_extmark', 0, 1, 0, 0, {hl_group = true, end_col = 2}},
  {'nvim_buf_set_extmark', 0, 1, 0, 0, {hl_group = 1, end_col = 2}},
  {'nvim_buf_set_extmark', 0, 1, 0, 0, {hl_group = 'Error', end_col = 'x'}},
  {'nvim_buf_set_extmark', 0, 1, 0, 0, {virt_text_pos = 'nope'}},
  {'nvim_buf_set_extmark', 0, 1, 99, 0, E}, {'nvim_buf_set_extmark', 0, 77, 0, 0, E},
  {'nvim_buf_get_extmarks', 0, 1, 0, -1, {details = true}},
  {'nvim_buf_get_extmarks', 0, 1, {0, 0}, {1, -1}, E}, {'nvim_buf_get_extmarks', 0, 1, {0}, -1, E},
  {'nvim_buf_get_extmarks', 0, 1, {0, 'x'}, -1, E}, {'nvim_buf_get_extmarks', 0, 1, 'x', -1, E},
  {'nvim_buf_get_extmarks', 0, 1, 77, -1, E}, {'nvim_buf_get_extmarks', 0, 1, -3, -1, E},
  {'nvim_buf_get_extmarks', 0, 1, 5, 5, E}, {'nvim__ns_set', 1, {wins = {'x'}}},
  {'nvim__ns_set', 1, {wins = {77}}},
  -- float configuration
  {'nvim_open_win', 0, false, {relative = 'editor', width = 5, height = 2, row = 0, col = 0, border = {'a', {'b', 'Error'}}, title = {{'t', 'Error'}}, footer = 'f'}},
  {'nvim_open_win', 0, false, {relative = 'editor', width = 5, height = 2, row = 0, col = 0, border = 'shadow', style = 'minimal'}},
}
local function float(key, value)
  local config = {relative = 'editor', width = 5, height = 2, row = 0, col = 0, [key] = value}
  if key:find('_pos') then config[key:gsub('_pos', '')] = 't' end
  if key:find('^title') or key:find('^footer') then config.border = 'single' end
  cases[#cases + 1] = {'nvim_open_win', 0, false, config}
end
for _, border in ipairs({'nope', 7, {}, {'a', 'b', 'c'}, {{}}, {{'a', 'b', 'c'}}, {{7}}, {7}, {'ab'}, {{'a', true}}, {'', 'a'}, 'a,b'}) do
  float('border', border)
end
for _, title in ipairs({7, {}, {'x'}, {{7}}, {{'x', true}}, ''}) do
  float('title', title)
  float('footer', title)
end
for _, bufpos in ipairs({{1}, {1, 'x'}, 7, {1, 1}}) do float('bufpos', bufpos) end
for _, pair in ipairs({{'title_pos', 'nope'}, {'footer_pos', 7}, {'anchor', 'XX'}, {'split', 'nope'}, {'relative', 'nope'}, {'relative', 7}, {'style', 'nope'}, {'win', 77}, {'nope', 1}, {'zindex', 0}, {'width', 'x'}, {'width', 0}}) do
  float(pair[1], pair[2])
end
vim.list_extend(cases, {
  -- messages, registers, context, input
  {'nvim_echo', {{'a'}, {'b', 'Error'}, {'c', 1}}, false, E}, {'nvim_echo', {'a'}, false, E},
  {'nvim_echo', {{}}, false, E}, {'nvim_echo', {{7}}, false, E}, {'nvim_echo', {{'a', true}}, false, E},
  {'nvim_echo', {{'a', 'b', 'c'}}, false, E}, {'nvim_echo', {{'a'}}, false, {id = 77}},
  {'nvim_echo', {{'a'}}, false, {id = 'mine'}}, {'nvim_echo', {{'a'}}, false, {kind = 'progress'}},
  {'nvim_echo', {{'a'}}, false, {kind = 'progress', status = 'nope', source = 's'}},
  {'nvim_echo', {{'a'}}, false, {kind = 'progress', status = 'running'}},
  {'nvim_echo', {{'a'}}, false, {kind = 'progress', status = 'running', source = 's', percent = 101}},
  {'nvim_echo', {{'a'}}, false, {kind = 'x', title = 't'}}, {'nvim_echo', {{'a'}}, false, {title = 't'}},
  {'nvim_put', {'p1', 'p2'}, 'l', true, true}, {'nvim_put', {'p1', 7}, 'c', true, true},
  {'nvim_put', {'p1'}, 'nope', true, true}, {'nvim_put', {}, 'c', true, true}, {'nvim_put', 'x', 'c', true, true},
  {'nvim_paste', 'pasted\nlines', true, -1}, {'nvim_paste', 'x', true, 9}, {'nvim_paste', 7, true, -1},
  {'nvim_buf_get_lines', 0, 0, -1, true},
  {'nvim_get_context', {types = {'nope'}}}, {'nvim_get_context', {types = {7, 'jumps'}}},
  {'nvim_get_context', {types = 'regs'}}, {'nvim_get_context', {nope = 1}},
  {'nvim_input_mouse', 'left', 'press', '', 0, 0, 0}, {'nvim_input_mouse', 'nope', 'press', '', 0, 0, 0},
  {'nvim_input_mouse', 'left', 'nope', '', 0, 0, 0}, {'nvim_input_mouse', 'left', 'press', 'C-?', 0, 0, 0},
  {'nvim_input_mouse', '', '', '', 0, 0, 0}, {'nvim_input_mouse', 'wheel', 'up', 'CS', 0, 0, 0},
  {'nvim__redraw', {range = {0, 1}}}, {'nvim__redraw', {range = {0}}}, {'nvim__redraw', {range = {-1, 1}}},
  {'nvim__redraw', {range = {0, -2}}}, {'nvim__redraw', {range = {0, 'x'}}}, {'nvim__redraw', {range = {0, -1}}},
  {'nvim__redraw', E}, {'nvim__redraw', {win = 77, valid = true}}, {'nvim__redraw', {win = 0, buf = 0}},
  -- highlights, variables, options, processes
  {'nvim_set_hl', 0, 'Mine', {fg = '#112233', bold = true}}, {'nvim_set_hl', 0, 'Mine', {fg = 'nope'}},
  {'nvim_set_hl', 0, 'Mine', {bold = 'x'}}, {'nvim_set_hl', 0, '', E}, {'nvim_set_hl', 0, 'Mine', {url = 'x'}},
  {'nvim_get_hl', 0, {name = 'Mine'}}, {'nvim_get_hl', 0, {name = 7}},
  {'nvim_get_hl_ns', {winid = 77}}, {'nvim_set_hl_ns', -1},
  {'nvim_set_var', 'v', {a = {1, 'x', true}}}, {'nvim_get_var', 'v'}, {'nvim_get_var', 'nope'},
  {'nvim_del_var', 'nope'}, {'nvim_set_var', '', 1}, {'nvim_set_var', 7, 1},
  {'nvim_set_vvar', 'count', 1}, {'nvim_set_vvar', 'errmsg', 7}, {'nvim_get_vvar', 'nope'},
  {'nvim_set_option_value', 'tabstop', 'x', E}, {'nvim_set_option_value', 'nope', 1, E},
  {'nvim_set_option_value', 'tabstop', 4, {scope = 7}}, {'nvim_set_option_value', 'tabstop', 4, {scope = 'x'}},
  {'nvim_get_option_value', 'tabstop', {buf = 77}}, {'nvim_get_option_value', 'tabstop', {win = 0, buf = 0}},
  {'nvim_get_proc', -1}, {'nvim_get_proc', 2147483647}, {'nvim_get_proc_children', 0},
  {'nvim_get_runtime_file', 'plugin/nope.vim', true}, {'nvim__get_runtime', {'nope.lua'}, true, E},
  {'nvim_ui_term_event', 'termresponse', 7}, {'nvim_ui_term_event', 'termresponse', 'abc'}, {'nvim_get_vvar', 'termresponse'},
  {'nvim_ui_term_event', 'other', 7},
  -- arrays of calls
  {'nvim_call_atomic', {{'nvim_get_var', {'v'}}, {'nvim_get_var', {'nope'}}, {'nvim_get_current_line', {}}}},
  {'nvim_call_atomic', {7}}, {'nvim_call_atomic', {{'x'}}}, {'nvim_call_atomic', {{7, {}}}},
  {'nvim_call_atomic', {{'nvim_get_var', 7}}}, {'nvim_call_atomic', {{'nope', {}}}}, {'nvim_call_atomic', 7},
  {'nvim_ui_attach', 80, 24, {rgb = 7}}, {'nvim_ui_attach', 80, 24, {nope = true}},
  {'nvim_ui_attach', 80, 24, {ext_linegrid = 'x'}}, {'nvim_ui_attach', 0, 24, E},
  {'nvim_ui_set_option', 'rgb', true},
})

vim.cmd('let g:doors = {}')
vim.cmd([[
function! Door(name, args) abort
  try
    return ['ok', call(a:name, a:args)]
  catch
    return ['err', substitute(v:exception, '^Vim[^:]*:', '', '')]
  endtry
endfunction
]])
local child = vim.fn.jobstart({vim.v.progpath, '--embed', '--headless', '--clean', '-n'}, {rpc = true})
local doors = {
  lua = function(name, args) return pcall(vim.api[name], unpack(args, 1, args.n)) end,
  vim = function(name, args) return pcall(vim.fn.Door, name, args) end,
  rpc = function(name, args) return pcall(vim.rpcrequest, child, name, unpack(args, 1, args.n)) end,
}
local out = assert(io.open(vim.env.PARITY_OUT, 'w'))
for _, door in ipairs({'rpc', 'vim', 'lua'}) do
  for _, case in ipairs(cases) do
    local name = case[1]
    local args = {n = #case - 1, unpack(case, 2, #case)}
    if door == 'vim' then args = {unpack(case, 2, #case)} end
    if door ~= 'rpc' and name:find('^nvim_ui_') then
      -- `nvim_ui_*` exist over RPC only.
    elseif door ~= 'lua' or vim.api[name] then
      local ok, value = doors[door](name, args)
      local label = door .. ' ' .. vim.inspect(case, {newline = '', indent = ''})
      out:write(vim.json.encode({label, ok, vim.inspect(value, {newline = ' ', indent = ''})}), '\n')
      out:flush()
    end
  end
end
-- Lua callbacks reach the command and autocommand handlers from Lua only.
local function lua_case(label, ...)
  local ok, value = pcall(...)
  out:write(vim.json.encode({'callback ' .. label, ok, vim.inspect(value)}), '\n')
end
local api, seen = vim.api, {}
lua_case('command', api.nvim_create_user_command, 'Cb', function(a) seen[#seen + 1] = a.args end, {nargs = 1, desc = 'd', complete = function() return {'one'} end, preview = function() return 0 end})
lua_case('command run', api.nvim_cmd, {cmd = 'Cb', args = {'z'}}, {})
lua_case('completion', vim.fn.getcompletion, 'Cb ', 'cmdline')
lua_case('command failure', api.nvim_create_user_command, 'Cb', function() end, {complete = function() end, addr = 7, nargs = 1})
lua_case('exists', api.nvim_create_user_command, 'Cb', function() end, {force = false})
lua_case('autocmd', function()
  api.nvim_create_autocmd('User', {pattern = 'Cb', callback = function(ev) seen[#seen + 1] = {ev.match, ev.data} end})
  api.nvim_exec_autocmds('User', {pattern = 'Cb', data = {k = {1, 2}}})
end)
lua_case('autocmd both', api.nvim_create_autocmd, 'User', {callback = function() end, command = 'x'})
lua_case('seen', function() return seen end)
out:close()
vim.cmd('qa!')
"""


def run(binary: Path, runtime: Path | None) -> list[list[object]]:
    with tempfile.TemporaryDirectory() as tmp:
        probe, out = Path(tmp, "probe.lua"), Path(tmp, "out.jsonl")
        probe.write_text(PROBE)
        env = dict(os.environ, PARITY_OUT=str(out), XDG_STATE_HOME=tmp, XDG_CONFIG_HOME=tmp)
        for name in ("VIMRUNTIME", "NVIM"):
            env.pop(name, None)
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        done = subprocess.run(
            [str(binary), "--headless", "--clean", "-n", "-c", f"luafile {probe}"],
            env=env, cwd=tmp, capture_output=True, text=True, timeout=180,
        )
        rows = [json.loads(line) for line in out.read_text().splitlines()] if out.exists() else []
        assert rows and rows[-1][0] == "callback seen", (
            f"{binary}: probe stopped after {rows[-1:]}: exit {done.returncode} {done.stderr[-800:]}"
        )
        return rows


def legacy_ui_events(binary: Path, runtime: Path | None, options: dict[str, bool]) -> list[object]:
    """The command line and menu events that a UI without `ext_linegrid` receives."""
    env = {k: v for k, v in os.environ.items() if k not in ("VIMRUNTIME", "NVIM")}
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    editor = subprocess.Popen(
        [str(binary), "--embed", "--clean", "-n"],
        env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
    )
    unpacker, events = msgpack.Unpacker(raw=False, strict_map_key=False), []

    def request(number: int, name: str, *args: object) -> None:
        editor.stdin.write(msgpack.packb([0, number, name, list(args)]))
        editor.stdin.flush()
        deadline = time.time() + 20
        while time.time() < deadline:
            unpacker.feed(os.read(editor.stdout.fileno(), 65536))
            replied = False
            for message in unpacker:
                if message[0] == 2 and message[1] == "redraw":
                    events.extend(
                        [event[0], call]
                        for event in message[2]
                        for call in event[1:]
                        if event[0].startswith(("cmdline_", "wildmenu_", "popupmenu_"))
                    )
                replied |= message[0] == 1 and message[1] == number
            if replied:
                return
        raise AssertionError(f"{binary}: no reply to {name}")

    try:
        request(1, "nvim_ui_attach", 60, 20, options)
        request(2, "nvim_command", "set wildmenu wildmode=full")
        keys = [":hi Err", "<C-u>", "set nu", "<Tab>", "<Tab>", "<Esc>"]
        keys += [":function! Fx()<CR>", "return 1<CR>", "endfunction<CR>", ":<Esc>"]
        for number, key in enumerate(keys):
            request(10 + 2 * number, "nvim_input", key)
            request(11 + 2 * number, "nvim_eval", "1")
        return events
    finally:
        editor.kill()
        editor.wait()


def comparable(row: list[object]) -> list[object]:
    """nvim reads a non-window in `wins` as an integer and prints that garbage as a window id."""
    if '{wins = { "x" }}' in row[0]:
        return [row[0], row[1], "Invalid " in row[2]]
    return row


def main() -> None:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    want, got = run(ORACLE, None), run(binary, ROOT / "runtime")
    assert [row[0] for row in want] == [row[0] for row in got], "the two editors ran different cases"
    bad = [(w, g) for w, g in zip(want, got) if comparable(w) != comparable(g)]
    for w, g in bad:
        print(f"{w[0]}\n  nvim 0.12.6: {w[1]} {w[2]}\n  this build:  {g[1]} {g[2]}")
    assert not bad, f"{len(bad)} of {len(want)} calls differ from nvim 0.12.6"
    for extra in ({}, {"ext_wildmenu": True}, {"ext_popupmenu": True}, {"ext_linegrid": True}):
        options = {"rgb": True, "ext_cmdline": True, **extra}
        want_events = legacy_ui_events(ORACLE, None, options)
        got_events = legacy_ui_events(binary, ROOT / "runtime", options)
        assert any(name == "cmdline_block_show" for name, _ in want_events), want_events
        assert got_events == want_events, f"{options}:\n{want_events}\n{got_events}"
    print(f"api_arg_decode_parity: ok ({len(want)} calls match nvim 0.12.6)")


if __name__ == "__main__":
    main()
