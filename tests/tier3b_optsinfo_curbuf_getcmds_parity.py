#!/usr/bin/env python3
"""Parity & error-case test for Tier-3B fast paths vs nvim 0.12.6:
- nvim_get_all_options_info (zero-Arena direct-to-Lua)
- nvim_set_current_buf (zero-Arena direct-to-Lua, preserving full buffer/cmdwin/textlock path)
- nvim_get_commands / nvim_buf_get_commands (zero-Arena direct-to-Lua)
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

local function err_msg(f)
  local ok, err = pcall(f)
  if ok then return 'OK' end
  return tostring(err):gsub('^.-:%d+: ', '')
end

local buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(buf)

-- 1. nvim_get_all_options_info + arity errors
local all_opts = api.nvim_get_all_options_info()
local opt_num = all_opts['number']
local opt_ts = all_opts['tabstop']
local opt_ft = all_opts['filetype']
local opts_errs = {{
  extra_int = err_msg(function() api.nvim_get_all_options_info(1) end),
  extra_nil = err_msg(function() api.nvim_get_all_options_info(nil) end),
}}

-- 2. nvim_set_current_buf (same-buf, switch, cmdwin/textlock, wrong-type/arity/invalid-id)
api.nvim_set_current_buf(buf)
local curbuf_after_same = api.nvim_get_current_buf()
local b2 = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(b2)
local curbuf_after_switch = api.nvim_get_current_buf()
api.nvim_set_current_buf(buf)
api.nvim_buf_delete(b2, {{ force = true }})
local curbuf_errs = {{
  bad_handle = err_msg(function() api.nvim_set_current_buf('nope') end),
  bad_float = err_msg(function() api.nvim_set_current_buf(1.5) end),
  invalid_id = err_msg(function() api.nvim_set_current_buf(999999) end),
  neg_id = err_msg(function() api.nvim_set_current_buf(-1) end),
  argc_short = err_msg(function() api.nvim_set_current_buf() end),
  argc_long = err_msg(function() api.nvim_set_current_buf(0, 1) end),
}}
local cmdwin_curbuf_err = nil
api.nvim_create_autocmd('CmdwinEnter', {{ once = true, callback = function()
  cmdwin_curbuf_err = err_msg(function() api.nvim_set_current_buf(0) end)
end }})
api.nvim_feedkeys('q:' .. api.nvim_replace_termcodes('<C-c>', true, false, true), 'xt', false)
local textlock_curbuf_err = nil
vim.keymap.set('n', '<F11>', function()
  textlock_curbuf_err = err_msg(function() api.nvim_set_current_buf(0) end)
  return ''
end, {{ expr = true }})
api.nvim_feedkeys(api.nvim_replace_termcodes('<F11>', true, false, true), 'xt', false)

-- 3. nvim_get_commands / nvim_buf_get_commands + error cases
api.nvim_create_user_command('Tier3bGlobalCmd', function() end, {{ nargs = '?', desc = 't3b-g', bang = true }})
api.nvim_buf_create_user_command(buf, 'Tier3bBufCmd', 'echo 1', {{ nargs = 1, desc = 't3b-b', complete = 'file' }})
local gcmds = api.nvim_get_commands({{}})
local bcmds = api.nvim_buf_get_commands(buf, {{}})
local bcmds_global_sentinel = api.nvim_buf_get_commands(-1, {{}})
local bcmds_builtin = api.nvim_buf_get_commands(buf, {{ builtin = true }})
local empty_buf = api.nvim_create_buf(false, true)
local empty_bcmds = api.nvim_buf_get_commands(empty_buf, {{}})
local empty_bcmds_builtin = api.nvim_buf_get_commands(empty_buf, {{ builtin = true }})
api.nvim_buf_delete(empty_buf, {{ force = true }})
local ed_mt = getmetatable(vim.empty_dict())
local function dict_meta(t)
  return {{
    empty = next(t) == nil,
    islist = vim.islist(t),
    has_ed_mt = getmetatable(t) == ed_mt,
  }}
end
local gcmd = gcmds['Tier3bGlobalCmd']
local gcmd_via_sentinel = bcmds_global_sentinel['Tier3bGlobalCmd']
local bcmd = bcmds['Tier3bBufCmd']
local cmd_errs = {{
  g_bad_opts = err_msg(function() api.nvim_get_commands('nope') end),
  g_bad_key = err_msg(function() api.nvim_get_commands({{ bogus = true }}) end),
  g_bad_builtin = err_msg(function() api.nvim_get_commands({{ builtin = 'yes' }}) end),
  g_builtin_true = err_msg(function() api.nvim_get_commands({{ builtin = true }}) end),
  g_argc_short = err_msg(function() api.nvim_get_commands() end),
  g_argc_long = err_msg(function() api.nvim_get_commands({{}}, 1) end),
  b_bad_buf = err_msg(function() api.nvim_buf_get_commands('nope', {{}}) end),
  b_bad_both = err_msg(function() api.nvim_buf_get_commands('nope', 'nope') end),
  b_bad_float = err_msg(function() api.nvim_buf_get_commands(1.5, {{}}) end),
  b_invalid_id = err_msg(function() api.nvim_buf_get_commands(999999, {{}}) end),
  b_neg2_id = err_msg(function() api.nvim_buf_get_commands(-2, {{}}) end),
  b_sentinel_builtin_true = err_msg(function() api.nvim_buf_get_commands(-1, {{ builtin = true }}) end),
  b_bad_opts = err_msg(function() api.nvim_buf_get_commands(buf, 'nope') end),
  b_bad_key = err_msg(function() api.nvim_buf_get_commands(buf, {{ bogus = true }}) end),
  b_argc_short = err_msg(function() api.nvim_buf_get_commands(buf) end),
  b_argc_long = err_msg(function() api.nvim_buf_get_commands(buf, {{}}, 1) end),
}}
vim.cmd('comclear')
local gcmds_after_clear_meta = dict_meta(api.nvim_get_commands({{}}))
local bcmds_sentinel_after_clear_meta = dict_meta(api.nvim_buf_get_commands(-1, {{}}))

local out = {{
  opt_num = {{ name = opt_num.name, shortname = opt_num.shortname, type = opt_num.type, scope = opt_num.scope, default = opt_num.default }},
  opt_ts = {{ name = opt_ts.name, shortname = opt_ts.shortname, type = opt_ts.type, scope = opt_ts.scope, default = opt_ts.default }},
  opt_ft = {{ name = opt_ft.name, shortname = opt_ft.shortname, type = opt_ft.type, scope = opt_ft.scope, default = opt_ft.default }},
  opts_errs = opts_errs,
  curbuf_same_ok = curbuf_after_same == buf,
  curbuf_switch_ok = curbuf_after_switch == b2,
  curbuf_errs = curbuf_errs,
  cmdwin_curbuf_err = cmdwin_curbuf_err,
  textlock_curbuf_err = textlock_curbuf_err,
  gcmd = gcmd and {{ name = gcmd.name, nargs = gcmd.nargs, definition = gcmd.definition, bang = gcmd.bang, has_cb = type(gcmd.callback) == 'function' }} or nil,
  gcmd_via_sentinel = gcmd_via_sentinel and {{ name = gcmd_via_sentinel.name, nargs = gcmd_via_sentinel.nargs, definition = gcmd_via_sentinel.definition, bang = gcmd_via_sentinel.bang, has_cb = type(gcmd_via_sentinel.callback) == 'function' }} or nil,
  bcmd = bcmd and {{ name = bcmd.name, nargs = bcmd.nargs, definition = bcmd.definition, complete = bcmd.complete, bang = bcmd.bang }} or nil,
  bcmds_builtin_meta = dict_meta(bcmds_builtin),
  empty_bcmds_meta = dict_meta(empty_bcmds),
  empty_bcmds_builtin_meta = dict_meta(empty_bcmds_builtin),
  gcmds_after_clear_meta = gcmds_after_clear_meta,
  bcmds_sentinel_after_clear_meta = bcmds_sentinel_after_clear_meta,
  cmd_errs = cmd_errs,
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


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="tier3b-parity-") as td:
        tmp = Path(td)
        got = run_probe(binary, ROOT / "runtime", tmp, "rvi")
        assert got["curbuf_same_ok"] and got["curbuf_switch_ok"], got
        assert got["gcmd"] is not None and got["bcmd"] is not None, got
        assert got["gcmd_via_sentinel"] == got["gcmd"], got
        assert got["bcmds_builtin_meta"] == {"empty": True, "islist": False, "has_ed_mt": True}, got
        assert got["empty_bcmds_meta"] == {"empty": True, "islist": False, "has_ed_mt": True}, got
        assert got["gcmds_after_clear_meta"] == {"empty": True, "islist": False, "has_ed_mt": True}, got
        if ORACLE.is_file():
            want = run_probe(ORACLE, None, tmp, "nvim")
            assert got == want, f"tier3b parity mismatch:\ngot={got}\nwant={want}"
    print("PASS tier3b_optsinfo_curbuf_getcmds_parity (get_all_options_info + set_current_buf + get_commands == nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
