#!/usr/bin/env python3
"""vim.diagnostic with buffer numbers that do not exist, and LSP range conversion (nvim 0.12.6).

Upstream raises 'Invalid buffer id' from every function that looks at the diagnostics of one
buffer. The end character of an LSP range is converted on the end line only when that line comes
after the start line, else on the start line.
"""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

SCRIPT = r"""
local ok, err = xpcall(function()
local out = {}
local api, D = vim.api, vim.diagnostic
D.config({ virtual_text = true, signs = true, underline = true, severity_sort = true })
local function show(value)
  local text = vim.inspect(value, { newline = ' ', indent = '' })
  -- Not compared: the line that raised, and namespace numbers.
  return (text:gsub('"[^" ]*:%d+: ', '"'):gsub('namespace = %d+', 'namespace = N'))
end
local function add(name, fn, ...)
  local result = vim.F.pack_len(pcall(fn, ...))
  result.n = nil
  out[#out + 1] = name .. ' => ' .. show(result)
end
local ns, empty = api.nvim_create_namespace('one'), api.nvim_create_namespace('empty')
api.nvim_buf_set_lines(0, 0, -1, true, { 'one two', 'three' })
local valid = api.nvim_get_current_buf()
local wiped = api.nvim_create_buf(false, true)
D.set(ns, wiped, { { lnum = 0, col = 0, message = 'gone' } })
api.nvim_buf_delete(wiped, { force = true })
local hidden = vim.fn.bufadd('never-loaded')
D.set(ns, hidden, { { lnum = 5, col = 1, message = 'hidden' } })
for _, buf in ipairs({ 99, -1, -5, wiped, hidden, valid, 0 }) do
  for _, space in ipairs({ false, ns, empty, 12345 }) do
    local n = space or nil
    local id = ('%d %s '):format(buf, space == ns and 'one' or space == empty and 'empty' or tostring(space))
    D.set(ns, valid, { { lnum = 0, col = 0, end_col = 3, message = 'msg', severity = 2 } })
    add(id .. 'get', D.get, buf, { namespace = n })
    add(id .. 'get list', D.get, buf, { namespace = n and { n } or nil, severity = 2, lnum = 0 })
    add(id .. 'count', D.count, buf, { namespace = n })
    add(id .. 'status', D.status, buf)
    add(id .. 'enabled', D.is_enabled, { bufnr = buf, ns_id = n })
    add(id .. 'next', D.get_next, { bufnr = buf, namespace = n, pos = { 1, 0 } })
    add(id .. 'prev', D.get_prev, { bufnr = buf, namespace = n, pos = { 1, 0 } })
    add(id .. 'hide', D.hide, n, buf)
    add(id .. 'show', D.show, n, buf)
    if n then
      add(id .. 'show given', D.show, n, buf, { { lnum = 0, col = 0, message = 'given', bufnr = buf } })
      add(id .. 'set', D.set, n, buf, { { lnum = 0, col = 0, message = 'set' } })
      add(id .. 'set none', D.set, n, buf, {})
    end
    add(id .. 'enable', D.enable, true, { bufnr = buf, ns_id = n })
    add(id .. 'disable', D.enable, false, { bufnr = buf, ns_id = n })
    D.enable(true)
    add(id .. 'float', function() return (D.open_float({ bufnr = buf, namespace = n })) end)
    pcall(vim.cmd, 'silent! only')
    add(id .. 'reset', D.reset, n, buf)
    add(id .. 'left', function() return { #D.get(), #D.get(valid), #D.get(hidden) } end)
    pcall(D.set, ns, hidden, { { lnum = 5, col = 1, message = 'hidden' } })
  end
end
add('get none', D.get, 99, { namespace = {} })
add('get string', D.get, 'x')
add('count string', D.count, 'x')

-- LSP ranges: forward, reversed, past the end, on missing lines.
api.nvim_buf_set_lines(0, 0, -1, true, { 'abcdef', '日本語 tail', '', '𐐀x𐐀y' })
api.nvim_buf_set_name(0, 'x.txt')
local uri = vim.uri_from_bufnr(0)
for _, from in ipairs({ { 0, 0 }, { 0, 4 }, { 1, 1 }, { 1, 4 }, { 2, 0 }, { 3, 3 }, { 9, 2 } }) do
  for _, to in ipairs({ { 0, 2 }, { 1, 2 }, { 1, 30 }, { 2, 3 }, { 3, 2 }, { 3, 5 }, { 9, 4 } }) do
    add('publish', vim.lsp.diagnostic.on_publish_diagnostics, nil, {
      uri = uri,
      diagnostics = { {
        message = 'm',
        range = {
          start = { line = from[1], character = from[2] },
          ['end'] = { line = to[1], character = to[2] },
        },
      } },
    }, { client_id = 1, method = 'textDocument/publishDiagnostics' })
    local d = D.get(0)[1]
    out[#out + 1] = ('range %s %s => %s'):format(show(from), show(to), show(d and { d.lnum, d.col, d.end_lnum, d.end_col }))
  end
end
vim.fn.writefile({ vim.json.encode(out) }, vim.env.OUT)
end, debug.traceback)
if not ok then
  io.stderr:write(err)
  vim.cmd('cquit 1')
end
vim.cmd('qa!')
"""


def run(binary: Path, home: Path) -> list[str]:
    home.mkdir()
    (home / "case.lua").write_text(SCRIPT)
    out = home / "out.json"
    env = dict(os.environ, OUT=str(out), HOME=str(home), XDG_STATE_HOME=str(home), NVIM_LOG_FILE=os.devnull)
    env.pop("VIMRUNTIME", None)
    if binary != ORACLE:
        env["VIMRUNTIME"] = str(ROOT / "runtime")
    proc = subprocess.run(
        [str(binary), "--clean", "-n", "--headless", "-S", "case.lua"],
        cwd=home, env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=30,
    )
    if not out.is_file():
        return [f"no result: rc={proc.returncode} {proc.stderr[-600:]}"]
    return json.loads(out.read_text())


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve()
    if not ORACLE.is_file():
        print(f"FAIL: nvim 0.12.6 not found at {ORACLE}", file=sys.stderr)
        return 1
    with tempfile.TemporaryDirectory(prefix="diagnostic-") as tmp:
        root = Path(tmp).resolve()
        got = run(binary, root / "rvim")
        want = run(ORACLE, root / "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if bad or len(got) != len(want):
        print(f"[FAIL] {len(bad)} of {len(want)} differ ({len(got)} rows from rvim)")
        for g, w in bad[:200]:
            print(f"  rvim {g[:260]}\n  nvim {w[:260]}")
        return 1
    print(f"diagnostic_invalid_buffer_parity: {len(want)}/{len(want)} match")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
