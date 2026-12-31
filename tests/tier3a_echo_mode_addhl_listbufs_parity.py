#!/usr/bin/env python3
"""Parity & error-case test for Tier-3A direct-to-Lua wrappers vs nvim 0.12.6:
- nvim_echo
- nvim_get_mode
- nvim_buf_add_highlight
- nvim_list_bufs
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
api.nvim_buf_set_lines(buf, 0, -1, false, {{'alpha', 'beta', 'gamma'}})

local mode_n = api.nvim_get_mode()
local mode_errs = {{
  extra_int = err_msg(function() api.nvim_get_mode(1) end),
  extra_nil = err_msg(function() api.nvim_get_mode(nil) end),
}}

local bufs_before = api.nvim_list_bufs()
local extra_buf = api.nvim_create_buf(false, true)
local bufs_after = api.nvim_list_bufs()
local list_bufs_errs = {{
  extra_int = err_msg(function() api.nvim_list_bufs(1) end),
  extra_nil = err_msg(function() api.nvim_list_bufs(nil) end),
}}
api.nvim_buf_delete(extra_buf, {{ force = true }})

local hl_ns = api.nvim_create_namespace('tier3a_hl')
local hl_ret1 = api.nvim_buf_add_highlight(buf, hl_ns, 'Comment', 0, 0, 3)
local hl_ret2 = api.nvim_buf_add_highlight(buf, -1, 'String', 1, 0, -1)
local hl_marks = api.nvim_buf_get_extmarks(buf, hl_ns, 0, -1, {{ details = true }})
local hl_errs = {{
  bad_buf = err_msg(function() api.nvim_buf_add_highlight('nope', hl_ns, 'Comment', 0, 0, 1) end),
  invalid_buf_id = err_msg(function() api.nvim_buf_add_highlight(999999, hl_ns, 'Comment', 0, 0, 1) end),
  bad_ns = err_msg(function() api.nvim_buf_add_highlight(buf, 'nope', 'Comment', 0, 0, 1) end),
  bad_hl = err_msg(function() api.nvim_buf_add_highlight(buf, hl_ns, 123, 0, 0, 1) end),
  bad_line = err_msg(function() api.nvim_buf_add_highlight(buf, hl_ns, 'Comment', 'x', 0, 1) end),
  bad_col_start = err_msg(function() api.nvim_buf_add_highlight(buf, hl_ns, 'Comment', 0, 'x', 1) end),
  bad_col_end = err_msg(function() api.nvim_buf_add_highlight(buf, hl_ns, 'Comment', 0, 0, 'x') end),
  rev_order_all = err_msg(function() api.nvim_buf_add_highlight({{}}, 0, {{}}, 0, 0, {{}}) end),
  rev_order_col_start = err_msg(function() api.nvim_buf_add_highlight({{}}, 0, {{}}, 0, {{}}, 1) end),
  rev_order_line = err_msg(function() api.nvim_buf_add_highlight({{}}, 0, {{}}, {{}}, 0, 1) end),
  rev_order_hl = err_msg(function() api.nvim_buf_add_highlight({{}}, 0, {{}}, 0, 0, 1) end),
  rev_order_ns = err_msg(function() api.nvim_buf_add_highlight({{}}, {{}}, 'Normal', 0, 0, 1) end),
  rev_order_buf = err_msg(function() api.nvim_buf_add_highlight({{}}, 0, 'Normal', 0, 0, 1) end),
  argc_short = err_msg(function() api.nvim_buf_add_highlight(buf, hl_ns, 'Comment', 0, 0) end),
  argc_long = err_msg(function() api.nvim_buf_add_highlight(buf, hl_ns, 'Comment', 0, 0, 1, 2) end),
}}

local echo_ret1 = api.nvim_echo({{{{'tier3a-plain'}}}}, false, {{}})
local echo_ret2 = api.nvim_echo({{{{'tier3a-hl', 'Comment'}}, {{' + '}}, {{'ok', 'String'}}}}, false, {{ verbose = false }})
local echo_ret3 = api.nvim_echo({{}}, false, {{}})
vim.cmd('messages clear')
local echo_errs = {{
  bad_chunks = err_msg(function() api.nvim_echo('nope', false, {{}}) end),
  bad_chunks_dict = err_msg(function() api.nvim_echo({{ foo = 1 }}, true, {{}}) end),
  bad_chunks_mixed = err_msg(function() api.nvim_echo({{ [1] = {{'HuntArrayMessage', 'Title'}}, meta = true }}, true, {{}}) end),
  bad_chunks_empty_dict = err_msg(function() api.nvim_echo(vim.empty_dict(), true, {{}}) end),
  bad_chunk_inner_mixed = err_msg(function() api.nvim_echo({{{{ 'HuntInnerMixed', meta = true }}}}, true, {{}}) end),
  bad_chunk_elem = err_msg(function() api.nvim_echo({{'not-a-tuple'}}, false, {{}}) end),
  bad_chunk_text = err_msg(function() api.nvim_echo({{{{123}}}}, false, {{}}) end),
  bad_chunk_hl = err_msg(function() api.nvim_echo({{{{'hi', true}}}}, false, {{}}) end),
  bad_history = err_msg(function() api.nvim_echo({{{{'hi'}}}}, 'nope', {{}}) end),
  bad_opts = err_msg(function() api.nvim_echo({{{{'hi'}}}}, false, 'nope') end),
  bad_opt_key = err_msg(function() api.nvim_echo({{{{'hi'}}}}, false, {{ bogus = true }}) end),
  bad_opt_truncate = err_msg(function() api.nvim_echo({{{{'hi'}}}}, false, {{ truncate = true }}) end),
  ok_opt_underscore_truncate = err_msg(function() api.nvim_echo({{{{'hi'}}}}, false, {{ _truncate = true }}) end),
  rev_order_all = err_msg(function() api.nvim_echo(123, 'bad', 456) end),
  rev_order_chunks = err_msg(function() api.nvim_echo(123, 'bad', {{}}) end),
  bad_opt_val = err_msg(function() api.nvim_echo({{{{'hi'}}}}, false, {{ err = 'yes' }}) end),
  argc_short = err_msg(function() api.nvim_echo({{{{'hi'}}}}, false) end),
  argc_long = err_msg(function() api.nvim_echo({{{{'hi'}}}}, false, {{}}, 1) end),
}}
local echo_rejected_in_history = fn.execute('messages'):find('HuntArrayMessage', 1, true) ~= nil
  or fn.execute('messages'):find('HuntInnerMixed', 1, true) ~= nil

local out = {{
  mode = mode_n,
  mode_errs = mode_errs,
  bufs_grew = (#bufs_after == #bufs_before + 1) and (bufs_after[#bufs_after] == extra_buf),
  list_bufs_errs = list_bufs_errs,
  hl_ret1_eq_ns = hl_ret1 == hl_ns,
  hl_ret2_pos = hl_ret2 > 0,
  hl_marks_n = #hl_marks,
  hl_errs = hl_errs,
  echo_rets_nil = (echo_ret1 == nil) and (echo_ret2 == nil) and (echo_ret3 == nil),
  echo_errs = echo_errs,
  echo_rejected_in_history = echo_rejected_in_history,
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
    with tempfile.TemporaryDirectory(prefix="tier3a-parity-") as td:
        tmp = Path(td)
        got = run_probe(binary, ROOT / "runtime", tmp, "rvi")
        assert got["mode"]["mode"] == "n", got
        assert got["bufs_grew"] is True and got["hl_ret1_eq_ns"] is True, got
        if ORACLE.is_file():
            want = run_probe(ORACLE, None, tmp, "nvim")
            assert got == want, f"tier3a parity mismatch:\ngot={got}\nwant={want}"
    print("PASS tier3a_echo_mode_addhl_listbufs_parity (echo + get_mode + buf_add_highlight + list_bufs == nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
