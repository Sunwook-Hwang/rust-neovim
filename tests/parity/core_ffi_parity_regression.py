#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim core helpers and the ffi.C symbols plugins use, rvim vs official Neovim.

vim.call, vim.funcref, vim.empty_dict, vim.keycode, vim.in_fast_event, vim.log, vim.loop,
vim.highlight, vim.print, vim.deprecate, vim.iconv, vim.stricmp, vim.str_utf_pos/start/end,
vim.str_utfindex, vim.str_byteindex, vim.region, vim.schedule_wrap, vim.on_key,
vim.rpcnotify/rpcrequest on a bad channel, vim.ui_attach/ui_detach, and through LuaJIT FFI:
Columns, Rows, State, display_tick, next_namespace_id, utf_ptr2len, block/unblock_autocmds,
CancelRedo, channel_close.
"""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
local api = vim.api
local ffi = require("ffi")
ffi.cdef[[
  void CancelRedo(void);
  int Columns;
  int Rows;
  int State;
  void block_autocmds(void);
  void unblock_autocmds(void);
  uint64_t display_tick;
  int next_namespace_id;
  int utf_ptr2len(const char *p);
  bool channel_close(uint64_t id, int part, const char **error);
]]
local r = {}
local function check(name, val) r[name] = val == nil and vim.NIL or val end
local ok, err = xpcall(function()
  check("vim_call_strlen", vim.call("strlen", "abcdef"))
  check("vim_funcref", vim.funcref("toupper")("hello"))
  check("vim_empty_dict", vim.json.encode(vim.empty_dict()))
  check("vim_keycode", vim.keycode("<CR><Esc>"))
  check("vim_in_fast_event", vim.in_fast_event())
  check("vim_log_levels_warn", vim.log.levels.WARN)
  check("vim_loop_cwd_is_cwd", vim.loop.cwd() == vim.fn.getcwd())
  check("vim_highlight_table", type(vim.highlight) == "table")
  check("vim_print_ret", vim.print("pb-test-val"))
  check("vim_deprecate_ok", pcall(vim.deprecate, "old_fn", "new_fn", "1.0"))
  check("vim_iconv", vim.iconv("hello", "utf-8", "latin1"))
  for _, pair in ipairs({ {"abc", "ABC"}, {"abc", "abd"}, {"abd", "abc"}, {"", ""} }) do
    check("stricmp_" .. pair[1] .. "_" .. pair[2], vim.stricmp(pair[1], pair[2]))
  end
  local sample = "aæ한😀z"
  check("str_utf_pos", vim.str_utf_pos(sample))
  for i = 1, #sample do
    check("str_utf_start_" .. i, vim.str_utf_start(sample, i))
    check("str_utf_end_" .. i, vim.str_utf_end(sample, i))
  end
  for _, enc in ipairs({ "utf-8", "utf-16", "utf-32" }) do
    check("str_utfindex_full_" .. enc, vim.str_utfindex(sample, enc))
    check("str_utfindex_4_" .. enc, vim.str_utfindex(sample, enc, 4))
    check("str_byteindex_2_" .. enc, vim.str_byteindex(sample, enc, 2))
    check("str_byteindex_nonstrict_" .. enc, vim.str_byteindex(sample, enc, 999, false))
  end
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, {"hello world", "second line", "third line"})
  local reg = vim.region(buf, {0, 2}, {1, 4}, "v", false)
  check("region_v", { reg[0], reg[1] })
  vim.schedule_wrap(function(x) vim.g.pb_sched_wrap = x end)(42)
  vim.wait(30000, function() return vim.g.pb_sched_wrap == 42 end)
  check("schedule_wrap", vim.g.pb_sched_wrap)
  local seen = ""
  local ns = vim.on_key(function(k) seen = seen .. k end)
  api.nvim_feedkeys("x", "tx", false)
  vim.on_key(nil, ns)
  check("on_key_capture", seen:find("x", 1, true) ~= nil)
  check("rpcnotify_invalid_chan", pcall(vim.rpcnotify, 999999, "ping"))
  check("rpcrequest_invalid_chan", pcall(vim.rpcrequest, 999999, "ping"))
  local ui_ns = api.nvim_create_namespace("pb_ui_test")
  check("ui_attach", pcall(vim.ui_attach, ui_ns, { ext_messages = true }, function() end))
  check("ui_detach", pcall(vim.ui_detach, ui_ns))
  check("ffi_columns", tonumber(ffi.C.Columns))
  check("ffi_rows", tonumber(ffi.C.Rows))
  check("ffi_state", tonumber(ffi.C.State))
  -- Internal counters: their values depend on startup internals; check the symbols resolve.
  check("ffi_display_tick_number", type(tonumber(ffi.C.display_tick)) == "number")
  check("ffi_next_namespace_id_positive", tonumber(ffi.C.next_namespace_id) > 0)
  check("ffi_utf_ptr2len", { ffi.C.utf_ptr2len("abc"), ffi.C.utf_ptr2len("한"), ffi.C.utf_ptr2len("😀") })
  check("ffi_block_cancel", pcall(function()
    ffi.C.block_autocmds()
    ffi.C.unblock_autocmds()
    ffi.C.CancelRedo()
  end))
  local errp = ffi.new("const char*[1]")
  check("ffi_channel_close_bad", ffi.C.channel_close(999999, 0, errp))
end, debug.traceback)
if not ok then r = { error = tostring(err) } end
vim.fn.writefile({ vim.json.encode(r) }, vim.env.PARITY_RESULT)
"""


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE, env={"LC_ALL": "C"},
                             check=lambda g: [f"rvim error: {g['error']}"] if "error" in g else []))
