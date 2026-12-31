#!/usr/bin/env python3
"""Parity & override-safety test for WS-C embedded stdlib LuaJIT bytecode."""

import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from _editor_env import editor_env, pinned_nvim

ROOT = Path(__file__).resolve().parents[1]


def run_nvim(binary: Path, runtime: Path | None, script: Path, extra_args=None) -> str:
    env = editor_env(binary, script.parent / "home", **({"VIMRUNTIME": str(runtime)} if runtime else {}))
    cmd = [
        str(binary),
        "--clean",
        "-n",
        "--headless",
        "-u",
        "NONE",
        *(extra_args or []),
        "-c",
        f"luafile {script}",
    ]
    res = subprocess.run(cmd, env=env, capture_output=True, text=True, timeout=60)
    if res.returncode != 0:
        raise RuntimeError(f"{binary} failed ({res.returncode}): {res.stderr}\n{res.stdout}")
    return res.stdout


def main() -> int:
    rvi = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    if not rvi.exists():
        print(f"SKIP: {rvi} not built", file=sys.stderr)
        return 1
    oracle = pinned_nvim()

    with tempfile.TemporaryDirectory(prefix="wsc-parity-") as td:
        tmp = Path(td)

        # 1. Standard loading + debug.getinfo source parity (with & without vim.loader)
        for use_loader in (False, True):
            out_rvi = tmp / f"std_rvi_{use_loader}.json"
            out_ora = tmp / f"std_ora_{use_loader}.json"
            for binary, rt, out_p in [
                (oracle, None, out_ora),
                (rvi, ROOT / "runtime", out_rvi),
            ]:
                script = tmp / f"std_{binary.name}_{use_loader}.lua"
                loader_line = "vim.loader.enable()" if use_loader else ""
                script.write_text(
                    f"""
{loader_line}
local mods = {{
  'vim.diagnostic',
  'vim.lsp',
  'vim.lsp.util',
  'vim.lsp.protocol',
  'vim.treesitter',
  'vim.treesitter.highlighter',
  'vim.filetype',
  'vim.hl',
  'vim.ui',
  'vim.uri',
}}
local res = {{}}
for _, m in ipairs(mods) do
  local ok, tbl = pcall(require, m)
  local keys, sources = {{}}, {{}}
  if ok and type(tbl) == 'table' then
    for k in pairs(tbl) do
      if type(k) == 'string' then keys[#keys + 1] = k end
    end
    table.sort(keys)
    for _, k in ipairs(keys) do
      local v = rawget(tbl, k)
      local info = type(v) == 'function' and debug.getinfo(v, 'S')
      if info and info.what ~= 'C' then
        sources[info.source:gsub(vim.pesc(vim.env.VIMRUNTIME), '$VIMRUNTIME')] = true
      end
    end
  end
  res[m] = {{ ok = ok, t = type(tbl), nkeys = #keys, sources = vim.fn.sort(vim.tbl_keys(sources)) }}
end
-- Check embedded loader direct return on rvi: a chunk from the binary names the file it stands for,
-- as the chunk that loadfile() reads from that file does.
local has_embedded = (vim.rvim ~= nil and vim.rvim.load_embedded_stdlib ~= nil)
local embedded_hit = false
local embedded_src_ok = false
if has_embedded then
  local p = vim.env.VIMRUNTIME .. '/lua/vim/diagnostic.lua'
  local fn = vim.rvim.load_embedded_stdlib(p)
  embedded_hit = (type(fn) == 'function')
  if embedded_hit then
    local info = debug.getinfo(fn, 'S')
    embedded_src_ok = (info.source == debug.getinfo(assert(loadfile(p)), 'S').source)
  end
end
res._meta = {{ has_embedded = has_embedded, embedded_hit = embedded_hit, embedded_src_ok = embedded_src_ok }}
local f = assert(io.open({json.dumps(str(out_p))}, 'w'))
f:write(vim.json.encode(res))
f:close()
vim.cmd('qa!')
"""
                )
                run_nvim(binary, rt, script)

            ora_d = json.loads(out_ora.read_text())
            rvi_d = json.loads(out_rvi.read_text())
            assert rvi_d["_meta"]["has_embedded"], "vim.rvim.load_embedded_stdlib missing"
            assert rvi_d["_meta"]["embedded_hit"], "embedded stdlib did not hit for vim/diagnostic.lua"
            assert rvi_d["_meta"]["embedded_src_ok"], "embedded stdlib debug.getinfo source mismatch"
            for m in ora_d:
                if m == "_meta":
                    continue
                if any(ora_d[m][k] != rvi_d[m][k] for k in ("ok", "t", "sources")):
                    raise AssertionError(f"Mismatch on {m} (loader={use_loader}): {ora_d[m]} vs {rvi_d[m]}")

        # 2. User rtp override MUST win over embedded stdlib (with and without vim.loader)
        override_dir = tmp / "user_rtp"
        (override_dir / "lua/vim").mkdir(parents=True)
        (override_dir / "lua/vim/ui.lua").write_text("return { _override_marker = 'USER_RTP_WINS' }\n")
        for use_loader in (False, True):
            out_p = tmp / f"override_{use_loader}.json"
            script = tmp / f"override_{use_loader}.lua"
            loader_line = "vim.loader.enable()" if use_loader else ""
            script.write_text(
                f"""
vim.opt.rtp:prepend({json.dumps(str(override_dir))})
{loader_line}
local ui = require('vim.ui')
local f = assert(io.open({json.dumps(str(out_p))}, 'w'))
f:write(vim.json.encode({{ marker = ui._override_marker }}))
f:close()
vim.cmd('qa!')
"""
            )
            run_nvim(rvi, ROOT / "runtime", script)
            got = json.loads(out_p.read_text())
            assert got.get("marker") == "USER_RTP_WINS", f"User rtp override failed (loader={use_loader}): {got}"

        # 3. Modified file inside VIMRUNTIME (different size) MUST load from disk, not embedded bytecode
        rt_copy = tmp / "rt_copy"
        (rt_copy / "lua/vim").mkdir(parents=True)
        shutil.copy2(ROOT / "runtime/lua/vim/ui.lua", rt_copy / "lua/vim/ui.lua")
        with open(rt_copy / "lua/vim/ui.lua", "a") as f:
            f.write("\n-- local disk edit\nM._disk_edit_marker = 'DISK_WINS'\n")
        # Wait: ui.lua returns M at end; replace with clean module of different size
        (rt_copy / "lua/vim/ui.lua").write_text("return { _disk_edit_marker = 'DISK_WINS_SIZE_DIFF' }\n")
        out_disk = tmp / "disk_edit.json"
        script_disk = tmp / "disk_edit.lua"
        script_disk.write_text(
            f"""
local p = vim.env.VIMRUNTIME .. '/lua/vim/ui.lua'
local fn = vim.rvim.load_embedded_stdlib(p)
local ui = require('vim.ui')
local f = assert(io.open({json.dumps(str(out_disk))}, 'w'))
f:write(vim.json.encode({{ embedded_returned_nil = (fn == nil), marker = ui._disk_edit_marker }}))
f:close()
vim.cmd('qa!')
"""
        )
        run_nvim(rvi, rt_copy, script_disk)
        got_disk = json.loads(out_disk.read_text())
        assert got_disk.get("embedded_returned_nil") is True, f"Expected nil on size mismatch: {got_disk}"
        assert got_disk.get("marker") == "DISK_WINS_SIZE_DIFF", f"Disk edit did not win: {got_disk}"

    print("PASS: wsc_embedded_stdlib_parity (10 stdlib modules x2 loader modes + user rtp override + disk edit fallback)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
