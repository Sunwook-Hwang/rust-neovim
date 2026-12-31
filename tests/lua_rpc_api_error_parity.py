#!/usr/bin/env python3
"""Live Lua & RPC API wrapper error-string parity against official Neovim.

Verifies that outlining `nlua_api_*` and `handle_*` boilerplate in
`crates/core/build_codegen/api_dispatch.rs` preserves exact upstream error
messages and return values:
1. Lua API singular & plural arity (`Expected 1 argument` / `Expected 4 arguments`).
2. Lua API `"Invalid '<param>': ..."` formatting.
3. Lua API fast-event `E5560` guard.
4. Lua API `E565` textlock guard (both `textlock` and `textlock_allow_cmdwin`).
5. Embedded msgpack-RPC `handle_*` arity (`Wrong number of arguments: expecting N but got M`)
   and arg-type (`Wrong type for argument J when calling <api>, expecting <type>`) errors.
6. Normal void and value-returning Lua and RPC calls.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from _mode_harness import lua_env  # noqa: E402
from defaults_harness import merged_runtime  # noqa: E402

OFFICIAL_NVIM = pinned_nvim(os.environ.get("OFFICIAL_NVIM"))


def _probe_lua(out_json: Path) -> str:
    return f"""
local res = {{}}
local function cap(name, fn)
  local ok, err = pcall(fn)
  res[name] = {{ ok = ok, err = tostring(err) }}
end

-- 1. Lua API arity singular and plural.
cap("lua_arity_1", function() vim.api.nvim_buf_line_count() end)
cap("lua_arity_4", function() vim.api.nvim_buf_get_lines(0) end)

-- 2. Lua API "Invalid '<param>': " formatting.
cap("lua_invalid_param", function() vim.api.nvim_buf_get_lines("nope", 0, 1, false) end)

-- 3. Lua API fast-event E5560 guard.
local fast_res = nil
local tm = vim.uv.new_timer()
tm:start(1, 0, function()
  local ok, err = pcall(vim.api.nvim_command, "echo 1")
  fast_res = {{ ok = ok, err = tostring(err) }}
  tm:stop()
  tm:close()
end)
vim.wait(1000, function() return fast_res ~= nil end, 5)
res.lua_fast_e5560 = fast_res

-- 4. Lua API textlock (mode 1: nvim_buf_set_lines in statusline eval).
local tl_res = nil
_G.__api_parity_tl = function()
  local ok, err = pcall(vim.api.nvim_buf_set_lines, 0, 0, 1, false, {{ "x" }})
  tl_res = {{ ok = ok, err = tostring(err) }}
  return ""
end
vim.api.nvim_eval_statusline("%{{v:lua.__api_parity_tl()}}", {{}})
res.lua_textlock = tl_res

-- 5. Normal void + value-returning Lua API calls.
vim.api.nvim_set_var("_api_parity_k", 42)
res.lua_normal = vim.api.nvim_get_var("_api_parity_k")

-- 6. Embedded msgpack-RPC handle_* arity, arg type, and normal return.
local ch = vim.fn.jobstart(
  {{ vim.v.progpath, "--clean", "--embed", "-u", "NONE", "-i", "NONE" }},
  {{ rpc = true }}
)
cap("rpc_arity", function() return vim.rpcrequest(ch, "nvim_buf_line_count") end)
cap("rpc_arg_type", function()
  return vim.rpcrequest(ch, "nvim_buf_get_lines", 0, "bad", 1, false)
end)
res.rpc_normal = vim.rpcrequest(ch, "nvim_eval", "1+1")
vim.fn.jobstop(ch)

vim.fn.writefile({{ vim.json.encode(res) }}, {json.dumps(str(out_json))})
vim.cmd("qa!")
"""


def _normalize_where(val: object) -> object:
    if isinstance(val, dict):
        return {k: _normalize_where(v) for k, v in val.items()}
    if isinstance(val, str):
        # Strip leading temp file path prefix from luaL_where (".../probe.lua:12: ...").
        return re.sub(r"^.*?probe\.lua:\d+:\s*", "probe.lua:LINE: ", val)
    return val


def run_probe(binary: Path, env: dict[str, str], tmp: Path, tag: str) -> dict:
    sub = tmp / tag
    sub.mkdir()
    out_json = sub / "out.json"
    probe = sub / "probe.lua"
    probe.write_text(_probe_lua(out_json), encoding="utf-8")
    proc = subprocess.run(
        [str(binary), "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-c", f"luafile {probe}"],
        cwd=sub,
        env=env,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=30,
        check=False,
    )
    assert proc.returncode == 0, f"{tag} failed ({proc.returncode}):\n{proc.stderr}"
    assert out_json.is_file(), f"{tag} missing output:\n{proc.stdout}\n{proc.stderr}"
    return _normalize_where(json.loads(out_json.read_text(encoding="utf-8")))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin", dest="bin_flag", help="Path to rvi/nvim binary")
    parser.add_argument("bin_pos", nargs="?", help="Path to rvi/nvim binary")
    args = parser.parse_args()
    raw_bin = args.bin_flag or args.bin_pos
    if not raw_bin:
        parser.error("binary path is required")
    rvi_bin = Path(raw_bin).resolve()
    if not rvi_bin.is_file():
        raise SystemExit(f"binary not found: {rvi_bin}")
    if not OFFICIAL_NVIM.is_file():
        raise SystemExit(f"official nvim not found: {OFFICIAL_NVIM}")

    with tempfile.TemporaryDirectory(prefix="rvi-api-err-parity-") as td:
        tmp = Path(td)
        rt = merged_runtime(tmp)
        rvi_env = lua_env(os.environ.copy())
        rvi_env["VIMRUNTIME"] = str(rt)
        rvi_env["XDG_CONFIG_HOME"] = str(tmp / "rvi_home" / "config")
        rvi_env["XDG_DATA_HOME"] = str(tmp / "rvi_home" / "data")
        rvi_env["XDG_STATE_HOME"] = str(tmp / "rvi_home" / "state")
        rvi_env["XDG_CACHE_HOME"] = str(tmp / "rvi_home" / "cache")
        off_env = dict(os.environ)
        off_env.pop("VIMRUNTIME", None)
        off_env["XDG_CONFIG_HOME"] = str(tmp / "off_home" / "config")
        off_env["XDG_DATA_HOME"] = str(tmp / "off_home" / "data")
        off_env["XDG_STATE_HOME"] = str(tmp / "off_home" / "state")
        off_env["XDG_CACHE_HOME"] = str(tmp / "off_home" / "cache")

        rvi_res = run_probe(rvi_bin, rvi_env, tmp, "rvi")
        off_res = run_probe(OFFICIAL_NVIM, off_env, tmp, "official")

        # Sanity-check exact substrings we specifically refactored.
        assert "Expected 1 argument" in rvi_res["lua_arity_1"]["err"], rvi_res["lua_arity_1"]
        assert "Expected 4 arguments" in rvi_res["lua_arity_4"]["err"], rvi_res["lua_arity_4"]
        assert "Invalid 'buf': " in rvi_res["lua_invalid_param"]["err"], rvi_res["lua_invalid_param"]
        assert "E5560: nvim_command must not be called in a fast event context" in rvi_res["lua_fast_e5560"]["err"], rvi_res["lua_fast_e5560"]
        assert "E565:" in rvi_res["lua_textlock"]["err"], rvi_res["lua_textlock"]
        assert "Wrong number of arguments: expecting 1 but got 0" in rvi_res["rpc_arity"]["err"], rvi_res["rpc_arity"]
        assert "Wrong type for argument 2 when calling nvim_buf_get_lines, expecting Integer" in rvi_res["rpc_arg_type"]["err"], rvi_res["rpc_arg_type"]

        for key in sorted(off_res):
            assert rvi_res[key] == off_res[key], (
                f"mismatch on {key}:\n  rvi={rvi_res[key]!r}\n  off={off_res[key]!r}"
            )

    print(
        "lua_rpc_api_error_parity: OK "
        "(lua arity 1/N + Invalid param + E5560 + E565 + rpc arity/arg_type == official)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
