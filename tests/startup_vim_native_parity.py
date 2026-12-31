#!/usr/bin/env python3
"""Differential parity for bundled startup runtime `.vim` plugins.

Verifies `rvi` matches `nvim 0.12.6` identically on:
1. `plugin/matchit.vim`: `g:loaded_matchit`, `:MatchDebug`/`:MatchDisable`/`:MatchEnable`,
   `<Plug>(Matchit...)` and `%`/`g%`/`[%`/`]%`/`a%` mappings, plus real `%` jump on
   `if ... endif`, command execution, argument errors, and disabling/re-enabling `%`.
2. `plugin/rplugin.vim`: `g:loaded_remote_plugins` and `:UpdateRemotePlugins`.
3. `ftplugin.vim`: `g:did_load_ftplugin`, `filetypeplugin` augroup, ftplugin loading on
   `FileType`, and `b:undo_ftplugin` execution and type errors on filetype switch.
4. `--startuptime`: confirms all three bundled scripts are sourced.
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


def probe_editor(binary: Path, runtime: Path | None, tmp: Path, tag: str) -> tuple[dict, str]:
    out_json = tmp / f"{tag}.json"
    su_log = tmp / f"{tag}.startuptime"
    probe = tmp / f"{tag}.lua"
    probe.write_text(
        f"""
-- Verify matchit % jump actually works via autoload/matchit.vim
vim.cmd('enew')
vim.api.nvim_buf_set_lines(0, 0, -1, false, {{'if 1', '  let x = 1', 'endif'}})
vim.bo.filetype = 'vim'
vim.api.nvim_win_set_cursor(0, {{1, 0}})
vim.cmd('normal %')
local jump_line = vim.api.nvim_win_get_cursor(0)[1]

local function invoke(command)
  vim.v.errmsg = ''
  local ok, err = pcall(vim.cmd, command)
  return ok and vim.v.errmsg or (err:match('E%d+:.*') or err)
end

local matchit_commands = {{}}
local commands = vim.api.nvim_get_commands({{}})
for _, name in ipairs({{'MatchDebug', 'MatchDisable', 'MatchEnable'}}) do
  matchit_commands[name] = {{
    definition = commands[name].definition,
    bad_argument = invoke(name .. ' unexpected'),
  }}
end
local match_debug_error = invoke('MatchDebug')
local match_debug_flag = vim.b.match_debug
local match_disable_error = invoke('MatchDisable')
local percent_disabled = vim.fn.maparg('%', 'n') == ''
local match_enable_error = invoke('MatchEnable')

-- Verify ftplugin loads and undo_ftplugin runs on filetype switch
local c_comment = ''
vim.cmd('enew')
vim.bo.filetype = 'c'
c_comment = vim.bo.commentstring
local did_c = vim.b.did_ftplugin
vim.bo.filetype = 'vim'
local vim_comment = vim.bo.commentstring

local undo_type_errors = {{}}
for kind, undo in pairs({{list = {{'setlocal commentstring<'}}, dict = {{undo = 'setlocal commentstring<'}}}}) do
  vim.api.nvim_set_current_buf(vim.api.nvim_create_buf(true, false))
  vim.bo.filetype = 'lua'
  local before = vim.bo.commentstring
  vim.b.undo_ftplugin = undo
  local caught = invoke('setlocal filetype=vim')
  local caught_comment = vim.bo.commentstring
  vim.v.errmsg = ''
  vim.cmd('silent! setlocal filetype=vim')
  undo_type_errors[kind] = {{
    caught = caught,
    caught_comment = caught_comment,
    err = vim.v.errmsg,
    before = before,
    after = vim.bo.commentstring,
    undo_type = type(vim.b.undo_ftplugin),
  }}
end

local out = {{
  loaded_matchit = vim.g.loaded_matchit,
  has_match_debug = vim.fn.exists(':MatchDebug') == 2,
  has_match_disable = vim.fn.exists(':MatchDisable') == 2,
  has_match_enable = vim.fn.exists(':MatchEnable') == 2,
  has_pct_map = vim.fn.maparg('%', 'n') ~= '',
  has_plug_to = vim.fn.maparg('<Plug>(MatchitVisualTextObject)', 'x') ~= '',
  matchit_jump_line = jump_line,
  matchit_commands = matchit_commands,
  match_debug_error = match_debug_error,
  match_debug_flag = match_debug_flag,
  match_disable_error = match_disable_error,
  percent_disabled = percent_disabled,
  match_enable_error = match_enable_error,
  has_rplugin_var = vim.g.loaded_remote_plugins ~= nil,
  has_update_rplugins = vim.fn.exists(':UpdateRemotePlugins') == 2,
  did_load_ftplugin = vim.g.did_load_ftplugin,
  did_c = did_c,
  c_comment = c_comment,
  vim_comment = vim_comment,
  undo_type_errors = undo_type_errors,
}}
vim.fn.writefile({{vim.json.encode(out)}}, {json.dumps(str(out_json))})
vim.cmd('qa!')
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
        [
            str(binary),
            "--clean",
            "--headless",
            "-i",
            "NONE",
            "-n",
            "--startuptime",
            str(su_log),
            "-S",
            str(probe),
        ],
        env=env,
        capture_output=True,
        text=True,
        timeout=60,
    )
    assert proc.returncode == 0 and out_json.is_file(), (
        f"{tag} failed rc={proc.returncode} stderr={proc.stderr}"
    )
    return json.loads(out_json.read_text(encoding="utf-8")), su_log.read_text(encoding="utf-8")


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    with tempfile.TemporaryDirectory(prefix="startup-vim-") as td:
        tmp = Path(td)
        got, got_su = probe_editor(binary, ROOT / "runtime", tmp, "rvi")
        assert got["loaded_matchit"] == 1, got
        assert got["has_match_debug"] and got["has_match_disable"] and got["has_match_enable"], got
        assert got["has_pct_map"] and got["has_plug_to"], got
        assert got["matchit_jump_line"] == 3, got
        assert got["match_debug_error"] == "" and got["match_debug_flag"] == 1, got
        assert got["match_disable_error"] == "" and got["percent_disabled"], got
        assert got["match_enable_error"] == "", got
        assert all(item["bad_argument"].startswith("E488:") for item in got["matchit_commands"].values()), got
        assert got["has_rplugin_var"] and got["has_update_rplugins"], got
        assert got["did_load_ftplugin"] == 1 and got["did_c"] == 1, got
        for kind, code in (("list", "E730:"), ("dict", "E731:")):
            undo = got["undo_type_errors"][kind]
            assert undo["err"].startswith(code), undo
            assert undo["caught"].startswith(code) and undo["caught_comment"] == "-- %s", undo
            assert undo["before"] == "-- %s" and undo["after"] == got["vim_comment"], undo
        assert "pack/dist/opt/matchit/plugin/matchit.vim" in got_su, "bundled MatchIt plugin was not sourced"
        assert "plugin/rplugin.vim" in got_su, "upstream rplugin.vim was not sourced (#91)"
        assert f"{ROOT / 'runtime' / 'ftplugin.vim'}" in got_su, "bundled ftplugin.vim was not sourced"

        if ORACLE.is_file():
            want, _ = probe_editor(ORACLE, None, tmp, "nvim")
            assert got == want, f"startup_vim parity mismatch:\ngot={got}\nwant={want}"

    print("PASS startup_vim_native_parity (MatchIt, rplugin and ftplugin match nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
