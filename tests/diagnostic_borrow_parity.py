#!/usr/bin/env python3
"""RS-031: the diagnostic store is read in place instead of cloned on every publish.

Parity with nvim: 1000 diagnostics in two namespaces over two buffers; set,
   show with virtual_text/signs/underline, get with filters, count, jumps,
   hide, show, reset of one namespace and then all, and DiagnosticChanged
   payload sizes. Results must equal nvim's.

Usage: diagnostic_borrow_parity.py [RVI_BINARY] (or --bin BINARY, or RVIM_BIN)
"""
# mode: Lua startup (--clean, NVIM_APPNAME=nvim through lua_env)
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
from _mode_harness import lua_env  # noqa: E402
from _editor_env import oracle_path

PROBE = r"""
local out = os.getenv('RS031_OUT')
local res, events = {}, {}
vim.api.nvim_create_autocmd('DiagnosticChanged', { callback = function(a)
  events[#events + 1] = { buf = a.buf == vim.api.nvim_get_current_buf() and 'cur' or 'other', n = #a.data.diagnostics }
end })
local l = {} for i = 1, 600 do l[i] = 'line ' .. i .. ' text here' end
local b1 = vim.api.nvim_get_current_buf()
vim.api.nvim_buf_set_lines(b1, 0, -1, false, l)
local b2 = vim.api.nvim_create_buf(true, false)
vim.api.nvim_buf_set_lines(b2, 0, -1, false, l)
local n1, n2 = vim.api.nvim_create_namespace('rs031a'), vim.api.nvim_create_namespace('rs031b')
local function mk(seed, count)
  local d = {}
  for i = 1, count do
    local ln = (i * seed) % 590
    d[#d + 1] = { lnum = ln, col = i % 5, end_lnum = ln, end_col = i % 5 + 3, severity = i % 4 + 1,
      message = 'msg ' .. seed .. ':' .. i, source = 'src' .. (i % 3), code = i, user_data = { k = i } }
  end
  return d
end
vim.diagnostic.config({ virtual_text = true, signs = true, underline = true })
vim.diagnostic.set(n1, b1, mk(7, 400))
vim.diagnostic.set(n2, b1, mk(11, 300))
vim.diagnostic.set(n1, b2, mk(13, 300))
local function sig(list)
  local t = {}
  for _, d in ipairs(list) do t[#t + 1] = table.concat({ d.lnum, d.col, d.severity, d.message, tostring(d.user_data and d.user_data.k) }, ',') end
  return t
end
res.get_all = #vim.diagnostic.get()
res.get_b1 = sig(vim.diagnostic.get(b1))
res.get_ns2 = sig(vim.diagnostic.get(b1, { namespace = n2, severity = vim.diagnostic.severity.WARN }))
res.get_lnum = sig(vim.diagnostic.get(b1, { lnum = 42 }))
res.count = vim.diagnostic.count(b1)
res.marks = #vim.api.nvim_buf_get_extmarks(b1, -1, 0, -1, {})
vim.api.nvim_win_set_cursor(0, { 100, 0 })
local nx = vim.diagnostic.get_next({ namespace = n1 }); res.next = nx and { nx.lnum, nx.col, nx.message }
local pv = vim.diagnostic.get_prev({ namespace = n1 }); res.prev = pv and { pv.lnum, pv.col, pv.message }
vim.diagnostic.hide(n1, b1); res.marks_hidden = #vim.api.nvim_buf_get_extmarks(b1, -1, 0, -1, {})
vim.diagnostic.show(n1, b1); res.marks_shown = #vim.api.nvim_buf_get_extmarks(b1, -1, 0, -1, {})
vim.diagnostic.hide(); res.marks_all_hidden = #vim.api.nvim_buf_get_extmarks(b1, -1, 0, -1, {})
vim.diagnostic.show()
vim.diagnostic.reset(n2, b1); res.after_reset = #vim.diagnostic.get(b1)
vim.diagnostic.reset(); res.after_reset_all = #vim.diagnostic.get()
res.marks_end = #vim.api.nvim_buf_get_extmarks(b1, -1, 0, -1, {})
res.events = events
local f = assert(io.open(out, 'w')); f:write(vim.json.encode(res)); f:close()
vim.cmd('qa!')
"""


def probe(binary, tmp, label, vimruntime):
    out = Path(tmp) / f"{label}.json"
    script = Path(tmp) / "probe.lua"
    script.write_text(PROBE, encoding="utf-8")
    env = lua_env()
    env["RS031_OUT"] = str(out)
    if vimruntime:
        env["VIMRUNTIME"] = vimruntime
    else:
        env.pop("VIMRUNTIME", None)
    proc = subprocess.run([binary, "--clean", "--headless", "-i", "NONE", "-n", "-S", str(script)],
                          env=env, capture_output=True, text=True, timeout=120, stdin=subprocess.DEVNULL)
    if not out.exists():
        raise SystemExit(f"FAIL: {label} wrote no result (exit {proc.returncode})\n{proc.stdout}{proc.stderr}")
    return json.loads(out.read_text(encoding="utf-8"))


def main():
    args = sys.argv[1:]
    if args[:1] == ["--bin"]:
        args = args[1:]
    rvi = args[0] if args else os.environ.get("RVIM_BIN") or "target/release/rvi"
    nvim = oracle_path()
    if not nvim:
        print("FAIL: official nvim not found in PATH", file=sys.stderr)
        return 1
    failed = False
    runtime = os.environ.get("VIMRUNTIME") or str(ROOT / "runtime")
    with tempfile.TemporaryDirectory(prefix="rs031-") as tmp:
        got = probe(rvi, tmp, "rvi", runtime)
        ref = probe(nvim, tmp, "nvim", None)
    for key in sorted(ref):
        if got.get(key) != ref[key]:
            print(f"RS-031 MISMATCH {key}: {str(got.get(key))[:300]} vs {str(ref[key])[:300]}", file=sys.stderr)
            failed = True
    if ref.get("get_all") != 1000:
        print(f"RS-031: nvim stored {ref.get('get_all')} diagnostics (probe broken)", file=sys.stderr)
        failed = True
    if failed:
        print("FAIL: diagnostic_borrow_parity")
        return 1
    print(f"PASS: diagnostic_borrow_parity ({len(ref)} checks)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
