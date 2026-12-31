#!/usr/bin/env python3
"""Parity & regression test for L4 Lua<->Rust API root fast path.

Verifies identical behavior to `nvim 0.12.6` across:
1. Direct stack-index reads (handles, integers, booleans, floats, borrowed strings)
   and exact validation error messages (wrong argc, wrong type, non-integral float).
2. KeyDict LuaRef bitmask cleanup (both zero-LuaRef KeyDicts like `set_extmark`/
   `eval_statusline`/`option` and LuaRef-bearing KeyDicts like `set_keymap` callback).
3. `nvim_eval_statusline` stack scratch buffer parity (plain + `highlights = true`).
4. `vim.fn.*` direct stack reads for nil, bool, int, float, string, embedded-NUL
   string, and table arguments, plus plain-ASCII builtin function name lookup.
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))


def run_probe(binary: Path, runtime: Path | None, tmp: Path, tag: str) -> dict:
    out_json = tmp / f"{tag}.json"
    script = tmp / f"{tag}.lua"
    script.write_text(
        f"""
local api = vim.api
local fn = vim.fn

local buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(buf)
api.nvim_buf_set_lines(buf, 0, -1, false, {{'alpha', 'beta', 'gamma', 'delta'}})
api.nvim_buf_set_var(buf, 'l4_int', 123)
api.nvim_buf_set_var(buf, 'l4_str', 'hello-l4')

-- 1. Validation errors (argc, type, non-integral float, bad keydict key)
local function err_msg(f)
  local ok, err = pcall(f)
  if ok then return 'OK' end
  -- Strip file:line prefix for cross-run comparison
  return tostring(err):gsub('^.-:%d+: ', '')
end

local errs = {{
  argc1 = err_msg(function() api.nvim_buf_line_count() end),
  argc2 = err_msg(function() api.nvim_buf_get_var(buf) end),
  bad_handle = err_msg(function() api.nvim_buf_line_count('nope') end),
  bad_str = err_msg(function() api.nvim_buf_get_var(buf, 99) end),
  bad_int_type = err_msg(function() api.nvim_buf_get_lines(buf, 'x', 2, false) end),
  bad_int_frac = err_msg(function() api.nvim_buf_get_lines(buf, 1.5, 2, false) end),
  bad_keydict = err_msg(function() api.nvim_buf_set_extmark(buf, api.nvim_create_namespace('e'), 0, 0, {{ bogus_key = 1 }}) end),
}}

-- 2. Direct stack reads + KeyDicts (both zero-LuaRef and callback-bearing)
local ns = api.nvim_create_namespace('l4_parity')
local id1 = api.nvim_buf_set_extmark(buf, ns, 0, 0, {{ end_col = 3, hl_group = 'Comment' }})
local id2 = api.nvim_buf_set_extmark(buf, ns, 1, 0, {{ sign_text = '+', sign_hl_group = 'DiffAdd', invalidate = true }})
local marks = api.nvim_buf_get_extmarks(buf, ns, 0, -1, {{ details = true }})
local called = 0
api.nvim_buf_set_keymap(buf, 'n', '<Plug>(L4TestCb)', '', {{ callback = function() called = called + 1 end }})
local km = api.nvim_buf_get_keymap(buf, 'n')

-- 3. nvim_eval_statusline (plain + highlights)
local stl_plain = api.nvim_eval_statusline('%l:%c %#Comment#hi%*', {{}})
local stl_hl = api.nvim_eval_statusline('%l:%c %#Comment#hi%*', {{ highlights = true }})

-- 4. vim.fn.* direct stack reads + full type round-trip (nil, v:null, bool, int, float,
--    short/long/empty string, Blob both directions, List, Dict, Funcref, user func, errors)
--    plus in-place string mutation regression (mkdir + isdirectory on same Lua string).
local sess_dir = {json.dumps(str(tmp / f"{tag}_sessions"))} .. '/'
local sess_len_before = #sess_dir
fn.mkdir(sess_dir, 'p')
local sess_dir_intact = (#sess_dir == sess_len_before)
  and (sess_dir:sub(-1) == '/')
  and (sess_dir:find('%z') == nil)
local sess_is_dir = fn.isdirectory(sess_dir)

local blob_path = {json.dumps(str(tmp / f"{tag}_blob.bin"))}
local blob_from_vim = fn.list2blob({{97, 0, 98, 255}})
fn.writefile(blob_from_vim, blob_path, 'b')
local blob_read_back = fn.readblob(blob_path)
local mp_blob = fn.msgpackdump({{'hi', 42}})
local mp_parsed = fn.msgpackparse(mp_blob)
local long_str = string.rep('x', 600)
vim.cmd('function! L4Add(a, b)\\n return a:a + a:b\\nendfunction')

local fn_res = {{
  strwidth = fn.strdisplaywidth('hello world'),
  strwidth_tab = fn.strdisplaywidth('\\t', 2),
  expand_t = fn.expand('%:t'),
  -- Scalars & empty/long strings
  type_nil = fn.type(nil),
  type_vnull = fn.type(vim.NIL),
  vnull_ret = fn.json_decode('null') == vim.NIL,
  type_bool_t = fn.type(true),
  type_bool_f = fn.type(false),
  bool_ret_t = fn.json_decode('true'),
  bool_ret_f = fn.json_decode('false'),
  type_int = fn.type(42),
  int_abs = fn.abs(-42),
  type_float = fn.type(3.25),
  float_abs = fn.abs(-2.5),
  type_str = fn.type('abc'),
  empty_str_len = fn.strlen(''),
  long_str_len = fn.strlen(long_str),
  -- In-place mutating builtin regression (f_mkdir strips trailing '/')
  sess_dir_intact = sess_dir_intact,
  sess_is_dir = sess_is_dir,
  -- Blob both directions
  type_nul = fn.type('a\\0b'),
  blob_in_len = fn.len('a\\0b'),
  blob_in_bytes = fn.blob2list('a\\0b'),
  blob_out_bytes = {{string.byte(blob_from_vim, 1, #blob_from_vim)}},
  blob_file_bytes = {{string.byte(blob_read_back, 1, #blob_read_back)}},
  blob_sha256 = fn.sha256('a\\0b'),
  blob_msgpack = mp_parsed,
  blob_as_str_err = err_msg(function() fn.isdirectory('a\\0b') end),
  -- List, Dict, Funcref, user function, and error fallbacks
  join_tbl = fn.join({{'x', 'y', 'z'}}, '-'),
  type_list = fn.type({{1, 2}}),
  list_rev = fn.reverse({{1, 2, 3}}),
  type_dict = fn.type({{a = 1}}),
  dict_ext = fn.extend({{a = 1}}, {{b = 2}}),
  funcref_call = fn.call(function(x) return x * 2 end, {{21}}),
  funcref_map = fn.map({{1, 2, 3}}, function(_, v) return v * 10 end),
  vim_funcref_ret_nil = fn['function']('strlen') == vim.NIL,
  user_func = fn.L4Add(19, 23),
  err_argc = err_msg(function() fn.strlen() end),
  err_unknown = err_msg(function() fn.no_such_builtin_l4_xyz() end),
}}

-- 5. :redrawstatus during macro replay (reg_executing != 0) preserves edits + statusline update
local macro_buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(macro_buf)
api.nvim_buf_set_lines(macro_buf, 0, -1, false, {{'m0', 'm1', 'm2', 'm3', 'm4'}})
vim.o.statusline = '%f:%l'
local mc_count = 0
local mc_au = api.nvim_create_autocmd('ModeChanged', {{
  callback = function()
    mc_count = mc_count + 1
    vim.cmd('redrawstatus')
  end,
}})
fn.setreg('q', 'A!\\x1bj')
vim.cmd('normal! gg4@q')
api.nvim_del_autocmd(mc_au)
local macro_lines = api.nvim_buf_get_lines(macro_buf, 0, -1, false)
api.nvim_set_current_buf(buf)
api.nvim_buf_delete(macro_buf, {{ force = true }})

-- 5. Tier-1 fast-path parity (vim.fn.getcwd, nvim_list_runtime_paths, nvim_get_autocmds + #94 + error cases)
local cwd_initial = fn.getcwd()
local cwd_sub_root = {json.dumps(str(tmp / f"{tag}_cwd_sub"))}
local cwd_before = cwd_sub_root .. '/before'
local cwd_after = cwd_sub_root .. '/after'
local cwd_other = cwd_sub_root .. '/other'
fn.mkdir(cwd_before, 'p')
fn.mkdir(cwd_other, 'p')
vim.cmd('lcd ' .. fn.fnameescape(cwd_before))
local cwd_lcd = fn.getcwd()
local cwd_global = fn.getcwd(-1, -1)
-- #94: renaming the :lcd directory must be reflected by 0-arg getcwd() (process cwd),
-- while getcwd(0) still returns the stored :lcd path.
assert(vim.uv.fs_rename(cwd_before, cwd_after))
local cwd_after_rename = fn.getcwd()
local cwd_scoped_after_rename = fn.getcwd(0)
local cwd_uv_after_rename = vim.uv.cwd()
-- #94: inside nvim_win_call on another window with a different :lcd, 0-arg getcwd()
-- must still match the real process cwd (nvim_win_call changes process cwd to target win).
vim.cmd('split')
local other_win = api.nvim_get_current_win()
vim.cmd('lcd ' .. fn.fnameescape(cwd_other))
vim.cmd('wincmd p')
local win_call_res = api.nvim_win_call(other_win, function()
  return {{ fn.getcwd(), fn.getcwd(0), vim.uv.cwd() }}
end)
api.nvim_win_close(other_win, true)
vim.cmd('lcd ' .. fn.fnameescape(cwd_initial))
local cwd_restored = fn.getcwd()
local getcwd_errs = {{
  bad_win = err_msg(function() fn.getcwd('badwin') end),
  bad_tab = err_msg(function() fn.getcwd(0, 'badtab') end),
  bad_neg = err_msg(function() fn.getcwd(-2) end),
  bad_scope_order = err_msg(function() fn.getcwd(0, -1) end),
  bad_win_id = err_msg(function() fn.getcwd(999) end),
  bad_tab_id = err_msg(function() fn.getcwd(0, 999) end),
  too_many = err_msg(function() fn.getcwd(0, 0, 0) end),
}}

local rtp_extra = {json.dumps(str(tmp / f"{tag}_rtp_extra"))}
fn.mkdir(rtp_extra, 'p')
vim.opt.runtimepath:append(rtp_extra)
local rtp_list = api.nvim_list_runtime_paths()
local rtp_ref = api.nvim_get_runtime_file('', true)
local rtp_matches_ref = (#rtp_list == #rtp_ref)
if rtp_matches_ref then
  for i = 1, #rtp_list do
    if rtp_list[i] ~= rtp_ref[i] then
      rtp_matches_ref = false
      break
    end
  end
end
local rtp_has_extra = rtp_list[#rtp_list] == rtp_extra
local rtp_errs = {{
  extra_int = err_msg(function() api.nvim_list_runtime_paths(1) end),
  extra_nil = err_msg(function() api.nvim_list_runtime_paths(nil) end),
  extra_two = err_msg(function() api.nvim_list_runtime_paths('a', 'b') end),
}}

local au_grp = api.nvim_create_augroup('Tier1ParityGrp', {{ clear = true }})
api.nvim_create_autocmd('BufEnter', {{ group = au_grp, pattern = '*.lua', command = 'echo 1' }})
api.nvim_create_autocmd('BufLeave', {{ group = au_grp, pattern = '*.rs', command = 'echo 2' }})
api.nvim_create_autocmd('BufEnter', {{ group = au_grp, buffer = buf, command = 'echo 3' }})
local au_single = api.nvim_get_autocmds({{ event = 'BufEnter', group = au_grp }})
local au_multi = api.nvim_get_autocmds({{ event = {{ 'BufEnter', 'BufLeave' }}, group = au_grp }})
local au_pat = api.nvim_get_autocmds({{ event = 'BufEnter', group = au_grp, pattern = '*.lua' }})
local au_buf = api.nvim_get_autocmds({{ event = 'BufEnter', group = au_grp, buffer = buf }})
local au_none = api.nvim_get_autocmds({{ event = 'WinClosed', group = au_grp }})
local au_errs = {{
  missing_arg = err_msg(function() api.nvim_get_autocmds() end),
  bad_opts_type = err_msg(function() api.nvim_get_autocmds('nope') end),
  bad_opt_key = err_msg(function() api.nvim_get_autocmds({{ bogus = 1 }}) end),
  bad_event = err_msg(function() api.nvim_get_autocmds({{ event = 'NoSuchEventXYZ' }}) end),
  bad_event_type = err_msg(function() api.nvim_get_autocmds({{ event = 123 }}) end),
  bad_event_item = err_msg(function() api.nvim_get_autocmds({{ event = {{ 123 }} }}) end),
  bad_group = err_msg(function() api.nvim_get_autocmds({{ group = 'NoSuchGroupXYZ' }}) end),
  bad_group_id = err_msg(function() api.nvim_get_autocmds({{ group = 999999 }}) end),
  bad_group_type = err_msg(function() api.nvim_get_autocmds({{ group = true }}) end),
  bad_pat_type = err_msg(function() api.nvim_get_autocmds({{ pattern = 123 }}) end),
  bad_pat_item = err_msg(function() api.nvim_get_autocmds({{ pattern = {{ 123 }} }}) end),
  conflict_pat_buf = err_msg(function() api.nvim_get_autocmds({{ pattern = '*.lua', buffer = buf }}) end),
  conflict_buf_buffer = err_msg(function() api.nvim_get_autocmds({{ buf = buf, buffer = buf }}) end),
  bad_buf_type = err_msg(function() api.nvim_get_autocmds({{ buffer = 'nope' }}) end),
  bad_buf_id = err_msg(function() api.nvim_get_autocmds({{ buffer = 999999 }}) end),
  bad_id_type = err_msg(function() api.nvim_get_autocmds({{ id = 'nope' }}) end),
}}

local tier1 = {{
  cwd_same_restored = cwd_restored == cwd_initial,
  cwd_lcd_changed = cwd_lcd ~= cwd_initial and cwd_lcd:sub(-6) == 'before',
  cwd_global_eq_initial = cwd_global == cwd_initial,
  cwd_rename_matches_uv = cwd_after_rename == cwd_uv_after_rename and cwd_after_rename:sub(-5) == 'after',
  cwd_scoped_keeps_lcd = cwd_scoped_after_rename:sub(-6) == 'before',
  cwd_win_call_matches_uv = win_call_res[1] == win_call_res[3] and win_call_res[1]:sub(-5) == 'other',
  cwd_win_call_scoped_other = win_call_res[2]:sub(-5) == 'other',
  getcwd_errs = getcwd_errs,
  rtp_count_positive = type(rtp_list) == 'table' and #rtp_list > 0,
  rtp_matches_ref = rtp_matches_ref,
  rtp_has_extra = rtp_has_extra,
  rtp_errs = rtp_errs,
  au_single_n = #au_single,
  au_multi_n = #au_multi,
  au_pat_n = #au_pat,
  au_pat_cmd = au_pat[1] and au_pat[1].command or nil,
  au_buf_n = #au_buf,
  au_buf_cmd = au_buf[1] and au_buf[1].command or nil,
  au_none_n = #au_none,
  au_errs = au_errs,
}}

-- Setting the same buffer still validates the viewport before the next redraw.
local win = api.nvim_get_current_win()
local switches = 0
local view_au = api.nvim_create_autocmd({{'BufEnter', 'BufLeave', 'WinEnter', 'WinLeave'}}, {{
  callback = function() switches = switches + 1 end,
}})
local function set_same_buf(win_arg, buf_arg)
  fn.winrestview({{ lnum = 1, col = 0, topline = 3 }})
  local before = fn.winsaveview().topline
  api.nvim_win_set_buf(win_arg, buf_arg)
  return {{before, fn.winsaveview().topline, api.nvim_win_get_buf(win) == buf}}
end
local same_buf_view = {{
  explicit = set_same_buf(win, buf),
  zero = set_same_buf(0, 0),
  switches = switches,
  invalid_win = err_msg(function() api.nvim_win_set_buf(-1, buf) end),
  invalid_buf = err_msg(function() api.nvim_win_set_buf(win, -1) end),
  wrong_type = err_msg(function() api.nvim_win_set_buf(win, 'bad') end),
  wrong_arity = err_msg(function() api.nvim_win_set_buf(win) end),
}}
api.nvim_del_autocmd(view_au)

-- 6. #98: :redrawstatus / :redrawstatus! / :redraw / :redrawtabline inside a macro
--    must evaluate statusline/tabline expressions synchronously before the next Ex command.
vim.g.r98_stl_calls = 0
vim.g.r98_tab_calls = 0
_G.R98Stl = function()
  vim.g.r98_stl_calls = vim.g.r98_stl_calls + 1
  return 'r98-stl'
end
_G.R98Tab = function()
  vim.g.r98_tab_calls = vim.g.r98_tab_calls + 1
  return 'r98-tab'
end
vim.o.laststatus = 2
vim.o.showtabline = 2
vim.wo.statusline = '%{{v:lua.R98Stl()}}'
vim.o.tabline = '%{{v:lua.R98Tab()}}'
vim.g.r98_trace = {{}}
fn.setreg('q', ':let g:r98_stl_calls=0 | redrawstatus | let g:r98_trace += [g:r98_stl_calls > 0]\\r', 'v')
fn.setreg('w', ':let g:r98_stl_calls=0 | redrawstatus! | let g:r98_trace += [g:r98_stl_calls > 0]\\r', 'v')
fn.setreg('e', ':let g:r98_stl_calls=0 | redraw | let g:r98_trace += [g:r98_stl_calls > 0]\\r', 'v')
fn.setreg('r', ':let g:r98_tab_calls=0 | redrawtabline | let g:r98_trace += [g:r98_tab_calls > 0]\\r', 'v')
vim.cmd('normal! 2@q@w@e@r')
local r98_trace = vim.g.r98_trace
vim.wo.statusline = ''
vim.o.tabline = ''

local out = {{
  v_int = api.nvim_buf_get_var(buf, 'l4_int'),
  v_str = api.nvim_buf_get_var(buf, 'l4_str'),
  lines = api.nvim_buf_get_lines(buf, 1, 3, false),
  mark_count = #marks,
  id_ok = id1 > 0 and id2 > 0,
  km_has_cb = #km == 1 and type(km[1].callback) == 'function',
  stl_plain = stl_plain,
  stl_hl_str = stl_hl.str,
  stl_hl_width = stl_hl.width,
  stl_hl_count = #(stl_hl.highlights or {{}}),
  errs = errs,
  fn_res = fn_res,
  tier1 = tier1,
  same_buf_view = same_buf_view,
  r98_trace = r98_trace,
  macro_lines = macro_lines,
  macro_mc_count = mc_count,
}}

-- A nested same-target setter must let showtabline refresh the split's view.
local main_tab = api.nvim_get_current_tabpage()
local splitkeep = {{}}
local split_lines = {{}}
for i = 1, 200 do split_lines[i] = ('line %03d'):format(i) end
vim.o.splitkeep = 'screen'
vim.o.splitbelow = true
vim.o.scrolloff = 0
for _, kind in ipairs({{'tab', 'win'}}) do
  vim.o.showtabline = 0
  vim.cmd.tabnew()
  local target = api.nvim_get_current_tabpage()
  api.nvim_buf_set_lines(0, 0, -1, true, split_lines)
  vim.cmd('normal! 84Gzt')
  vim.cmd.split()
  vim.cmd('normal! 110Gzt')
  vim.cmd('resize 8')
  api.nvim_win_set_cursor(0, {{118, 0}})
  vim.cmd('redraw!')
  api.nvim_set_current_tabpage(main_tab)
  api.nvim_create_autocmd('TabEnter', {{ nested = true, once = true, callback = function()
    local current = api.nvim_get_current_win()
    local before = fn.getwininfo(current)[1]
    if kind == 'tab' then api.nvim_set_current_tabpage(target) else api.nvim_set_current_win(current) end
    vim.o.showtabline = 2
    local after = fn.getwininfo(current)[1]
    splitkeep[kind] = {{before.height - after.height, after.topline - before.topline, after.botline - before.botline}}
  end }})
  api.nvim_set_current_tabpage(target)
  vim.cmd('tabclose!')
end
out.splitkeep = splitkeep

local function same_target_errors()
  return {{
    buf = err_msg(function() api.nvim_set_current_buf(0) end),
    win = err_msg(function() api.nvim_set_current_win(0) end),
    tab = err_msg(function() api.nvim_set_current_tabpage(0) end),
    win_buf = err_msg(function() api.nvim_win_set_buf(0, 0) end),
  }}
end
vim.bo.modifiable = false
vim.bo.readonly = true
out.readonly_setters = same_target_errors()
api.nvim_create_autocmd('CmdwinEnter', {{ once = true, callback = function()
  out.cmdwin_setters = same_target_errors()
end }})
api.nvim_feedkeys('q:' .. api.nvim_replace_termcodes('<C-c>', true, false, true), 'xt', false)
vim.keymap.set('n', '<F12>', function()
  out.textlock_setters = same_target_errors()
  return ''
end, {{ expr = true }})
api.nvim_feedkeys(api.nvim_replace_termcodes('<F12>', true, false, true), 'xt', false)

-- #93: vim.text.diff ctxlen parity (negative, zero, normal, large + error cases)
local d93_a = 'same\\nkeep\\nshort line\\nlonger line\\n'
local d93_b = 'same\\nkeep\\nshort longer line\\nshort line\\n'
out.diff93 = {{
  ctx_neg1 = vim.text.diff(d93_a, d93_b, {{ ctxlen = -1 }}),
  ctx_neg5 = vim.text.diff(d93_a, d93_b, {{ ctxlen = -5 }}),
  ctx_zero = vim.text.diff(d93_a, d93_b, {{ ctxlen = 0 }}),
  ctx_three = vim.text.diff(d93_a, d93_b, {{ ctxlen = 3 }}),
  ctx_large = vim.text.diff(d93_a, d93_b, {{ ctxlen = 1000 }}),
  ctx_neg1_indices = vim.text.diff(d93_a, d93_b, {{ ctxlen = -1, result_type = 'indices' }}),
  errs = {{
    missing_args = err_msg(function() vim.text.diff(d93_a) end),
    bad_a = err_msg(function() vim.text.diff(123, d93_b) end),
    bad_b = err_msg(function() vim.text.diff(d93_a, 123) end),
    bad_opts = err_msg(function() vim.text.diff(d93_a, d93_b, 'nope') end),
    bad_ctxlen = err_msg(function() vim.text.diff(d93_a, d93_b, {{ ctxlen = 'nope' }}) end),
    bad_key = err_msg(function() vim.text.diff(d93_a, d93_b, {{ bogus_key = 1 }}) end),
  }},
}}
fn.writefile({{vim.json.encode(out)}}, {json.dumps(str(out_json))})
""",
        encoding="utf-8",
    )
    env = {k: v for k, v in os.environ.items() if k not in ("NVIM", "VIMRUNTIME")}
    env.update({
        "XDG_STATE_HOME": str(tmp / f"{tag}_state"),
        "XDG_DATA_HOME": str(tmp / f"{tag}_data"),
        "XDG_CACHE_HOME": str(tmp / f"{tag}_cache"),
        "TERM": "xterm-256color",
    })
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    proc = subprocess.run(
        [str(binary), "--headless", "--clean", "-i", "NONE", "-n", "-l", str(script)],
        env=env,
        capture_output=True,
        text=True,
        timeout=60,
    )
    assert proc.returncode == 0 and out_json.is_file(), (
        f"{tag} failed rc={proc.returncode} stderr={proc.stderr}"
    )
    return json.loads(out_json.read_text(encoding="utf-8"))


def run_embed_redrawstatus_probe(binary: Path, runtime: Path | None, tmp: Path, tag: str) -> dict:
    """Verify :redrawstatus macro deferral invariants on a real --embed remote UI."""
    out_json = tmp / f"{tag}_embed.json"
    driver = tmp / f"{tag}_embed_driver.lua"
    child_env_rt = str(runtime) if runtime is not None else ""
    driver.write_text(
        f"""
local child_bin = {json.dumps(str(binary))}
local child_rt = {json.dumps(child_env_rt)}
local job_opts = {{ rpc = true }}
if child_rt ~= '' then
  job_opts.env = {{ VIMRUNTIME = child_rt }}
end
local chan = vim.fn.jobstart({{ child_bin, '--embed', '--clean', '-n', '-i', 'NONE' }}, job_opts)
assert(chan > 0, 'failed to start --embed child')

local function req(method, ...)
  return vim.rpcrequest(chan, method, ...)
end

req('nvim_ui_attach', 50, 12, {{}})
req('nvim_exec_lua', [[
  vim.o.laststatus = 2
  vim.o.cmdheight = 1
  vim.g.stl_tag = 'INIT'
  vim.o.statusline = 'STL:%{{g:stl_tag}}:%l'
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {{'m0', 'm1', 'm2', 'm3', 'm4'}})
  vim.api.nvim_create_autocmd('ModeChanged', {{
    callback = function()
      vim.cmd('redrawstatus')
    end,
  }})
  function _G.row11()
    local chars = {{}}
    for c = 1, 50 do chars[c] = vim.fn.screenstring(11, c) end
    return table.concat(chars):gsub('%s+$', '')
  end
  function _G.do_bang()
    vim.g.stl_tag = 'FORCE_BANG'
    vim.cmd('redrawstatus!')
    vim.g.seen_bang = _G.row11()
  end
  function _G.do_redraw()
    vim.g.stl_tag = 'AFTER_REDRAW'
    vim.cmd('redrawstatus')
    vim.cmd('redraw')
    vim.g.seen_redraw = _G.row11()
  end
  function _G.do_sleep()
    vim.g.stl_tag = 'BEFORE_SLEEP'
    vim.cmd('redrawstatus')
    vim.cmd('sleep 10m')
    vim.g.seen_sleep = _G.row11()
  end
  function _G.do_getchar()
    vim.g.stl_tag = 'BEFORE_GETCHAR'
    vim.cmd('redrawstatus')
    vim.fn.timer_start(15, function() vim.g.seen_getchar = _G.row11() end)
    vim.g.gc = vim.fn.getchar()
  end
  function _G.do_input()
    vim.g.stl_tag = 'BEFORE_INPUT'
    vim.cmd('redrawstatus')
    vim.fn.timer_start(15, function() vim.g.seen_input = _G.row11() end)
    vim.g.inp = vim.fn.input('P: ')
  end
  vim.cmd('redraw!')
]], {{}})

-- (1) + (4): Macro replay with ModeChanged -> :redrawstatus, then verify full --embed grid
req('nvim_exec_lua', [[
  vim.g.stl_tag = 'AFTER_MACRO'
  vim.fn.setreg('q', 'A!' .. string.char(27) .. 'j')
]], {{}})
req('nvim_feedkeys', 'gg4@q', 'ntx', false)
local after_macro = req('nvim_exec_lua', [[
  vim.cmd('redraw')
  local rows = {{}}
  for r = 1, 12 do
    local chars = {{}}
    for c = 1, 50 do
      chars[c] = vim.fn.screenstring(r, c)
    end
    rows[r] = table.concat(chars):gsub('%s+$', '')
  end
  return {{
    lines = vim.api.nvim_buf_get_lines(0, 0, -1, false),
    grid = rows,
  }}
]], {{}})

-- (3) :redrawstatus!, (2a) :redraw, (2b) :sleep inside a macro
local sync_res = req('nvim_exec_lua', [[
  local cr = string.char(13)
  vim.fn.setreg('b', ':lua do_bang()' .. cr)
  vim.cmd('normal! @b')
  vim.fn.setreg('r', ':lua do_redraw()' .. cr)
  vim.cmd('normal! @r')
  vim.fn.setreg('s', ':lua do_sleep()' .. cr)
  vim.cmd('normal! @s')
  vim.fn.setreg('g', ':lua do_getchar()' .. cr, 'c')
  vim.fn.setreg('i', ':lua do_input()' .. cr, 'c')
  return {{
    seen_bang = vim.g.seen_bang,
    seen_redraw = vim.g.seen_redraw,
    seen_sleep = vim.g.seen_sleep,
  }}
]], {{}})

-- (2c): getchar() inside an interactive macro flushes deferred :redrawstatus before waiting
req('nvim_input', '@g')
vim.wait(40)
req('nvim_input', 'x')
vim.wait(40)

-- (2d): input() inside an interactive macro flushes deferred :redrawstatus before prompting
req('nvim_input', '@i')
vim.wait(40)
req('nvim_input', 'ok<CR>')
vim.wait(40)

local wait_res = req('nvim_exec_lua', [[
  return {{
    seen_getchar = {{ stl = vim.g.seen_getchar, gc = vim.g.gc }},
    seen_input = {{ stl = vim.g.seen_input, inp = vim.g.inp }},
  }}
]], {{}})

pcall(vim.fn.jobstop, chan)
local out = {{
  after_macro = after_macro,
  seen_bang = sync_res.seen_bang,
  seen_redraw = sync_res.seen_redraw,
  seen_sleep = sync_res.seen_sleep,
  seen_getchar = wait_res.seen_getchar,
  seen_input = wait_res.seen_input,
}}
vim.fn.writefile({{vim.json.encode(out)}}, {json.dumps(str(out_json))})
""",
        encoding="utf-8",
    )
    env = {k: v for k, v in os.environ.items() if k not in ("NVIM", "VIMRUNTIME")}
    env.update({
        "XDG_STATE_HOME": str(tmp / f"{tag}_emb_state"),
        "XDG_DATA_HOME": str(tmp / f"{tag}_emb_data"),
        "XDG_CACHE_HOME": str(tmp / f"{tag}_emb_cache"),
        "TERM": "xterm-256color",
    })
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    proc = subprocess.run(
        [str(binary), "--headless", "--clean", "-i", "NONE", "-n", "-l", str(driver)],
        env=env,
        capture_output=True,
        text=True,
        timeout=60,
    )
    assert proc.returncode == 0 and out_json.is_file(), (
        f"{tag} embed probe failed rc={proc.returncode} stderr={proc.stderr}"
    )
    return json.loads(out_json.read_text(encoding="utf-8"))


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="l4-api-") as td:
        tmp = Path(td)
        got = run_probe(binary, ROOT / "runtime", tmp, "rvi")
        view = got["same_buf_view"]
        splitkeep = got["splitkeep"]
        assert (
            view["explicit"] == view["zero"] == [3, 1, True] and view["switches"] == 0
            and splitkeep == {"tab": [1, 1, 0], "win": [1, 1, 0]}
        ), (view, splitkeep)
        assert set(got["readonly_setters"].values()) == {"OK"}, got["readonly_setters"]
        assert all(msg.startswith("E11:") for msg in got["cmdwin_setters"].values()), got["cmdwin_setters"]
        assert all(msg.startswith("E565:") for msg in got["textlock_setters"].values()), got["textlock_setters"]
        assert got["v_int"] == 123 and got["v_str"] == "hello-l4", got
        assert got["lines"] == ["beta", "gamma"], got
        assert got["mark_count"] == 2 and got["id_ok"] and got["km_has_cb"], got
        assert got["fn_res"]["strwidth"] == 11 and got["fn_res"]["join_tbl"] == "x-y-z", got
        assert got["fn_res"]["sess_dir_intact"] is True and got["fn_res"]["sess_is_dir"] == 1, got
        assert got["fn_res"]["blob_out_bytes"] == [97, 0, 98, 255], got
        assert got["fn_res"]["blob_file_bytes"] == [97, 0, 98, 255], got
        assert got["fn_res"]["funcref_call"] == 42 and got["fn_res"]["user_func"] == 42, got
        got_emb = run_embed_redrawstatus_probe(binary, ROOT / "runtime", tmp, "rvi")
        assert "STL:AFTER_MACRO:5" in got_emb["after_macro"]["grid"][10], got_emb
        assert "STL:FORCE_BANG:" in got_emb["seen_bang"], got_emb
        assert "STL:AFTER_REDRAW:" in got_emb["seen_redraw"], got_emb
        assert "STL:BEFORE_SLEEP:" in got_emb["seen_sleep"], got_emb
        assert "STL:BEFORE_GETCHAR:" in got_emb["seen_getchar"]["stl"], got_emb
        assert got_emb["seen_getchar"]["gc"] == ord("x"), got_emb
        assert "STL:BEFORE_INPUT:" in got_emb["seen_input"]["stl"], got_emb
        assert got_emb["seen_input"]["inp"] == "ok", got_emb
        if ORACLE.is_file():
            want = run_probe(ORACLE, None, tmp, "nvim")
            assert got == want, f"L4 API parity mismatch:\ngot={got}\nwant={want}"
            want_emb = run_embed_redrawstatus_probe(ORACLE, None, tmp, "nvim")
            assert got_emb == want_emb, f"embed redrawstatus parity mismatch:\ngot={got_emb}\nwant={want_emb}"
    print("PASS lua_api_fast_path_parity (direct stack reads + KeyDict mask + eval_statusline + vim.fn + --embed macro redrawstatus == nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
