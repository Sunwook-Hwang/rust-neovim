#!/usr/bin/env python3
"""Wrapped lines and text heights match Neovim with the one-entry breakindent cache.

The formatlistpat program is cached separately. After every step, the screen rows and
`nvim_win_text_height()` must equal nvim's. Steps cover two windows on one buffer
with different 'breakindentopt', page scrolling, edits, undo, 'formatlistpat',
'tabstop', 'vartabstop', 'list' with and without a tab in 'listchars', 'showbreak'
with sbr, shift, min, list:N, list:-1, column:N, and a second buffer.

Usage: breakindent_direct_parity.py [RVI_BINARY]
"""
# mode: Lua startup (--clean, NVIM_APPNAME=nvim through lua_env)
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
from _mode_harness import lua_env  # noqa: E402
from _editor_env import oracle_path

PROBE = r"""
local out = os.getenv('RS056_OUT')
local api = vim.api
vim.o.columns = 60
vim.o.lines = 24
local words = { 'alpha', 'beta', 'gamma', 'delta', 'eps', 'zeta' }
local function text(i, n)
  local t = {}
  for k = 1, n do t[#t + 1] = words[(i * 7 + k) % #words + 1] end
  return table.concat(t, ' ')
end
local prefixes = { '- ', '1. ', '    ', '\t', '  * ', '', '12) ', '\t  3: ', '  ' }
local lines = {}
for i = 1, 120 do lines[i] = prefixes[i % #prefixes + 1] .. text(i, 12 + i % 17) end
local result = {}
local function snap(label)
  vim.cmd('redraw!')
  local rows = {}
  for r = 1, vim.o.lines - 1 do
    local s = {}
    for c = 1, vim.o.columns do s[#s + 1] = vim.fn.screenstring(r, c) end
    rows[r] = table.concat(s)
  end
  local heights = {}
  for _, win in ipairs(api.nvim_tabpage_list_wins(0)) do
    local h = {}
    local buf = api.nvim_win_get_buf(win)
    for l = 1, api.nvim_buf_line_count(buf) do
      h[l] = api.nvim_win_text_height(win, { start_row = l - 1, end_row = l - 1 }).all
    end
    heights[#heights + 1] = h
  end
  result[#result + 1] = { label = label, rows = rows, heights = heights }
end
local function run()
api.nvim_buf_set_lines(0, 0, -1, false, lines)
vim.wo.wrap = true
vim.wo.breakindent = true
snap('plain')
vim.cmd('vsplit')
vim.wo.breakindentopt = 'list:-1'
snap('split list:-1')
for i = 1, 6 do
  vim.cmd('exe "normal! \\<C-f>"')
  snap('scroll ' .. i)
end
vim.cmd('wincmd p')
vim.wo.breakindentopt = 'shift:2,min:30,list:3'
for i = 1, 4 do
  vim.cmd('exe "normal! \\<C-f>"')
  snap('scroll list:3 ' .. i)
end
api.nvim_buf_set_text(0, 40, 0, 40, 0, { '    ' })
api.nvim_buf_set_text(0, 41, 0, 41, 2, { '' })
snap('edit indent')
vim.cmd('normal! gg')
api.nvim_buf_set_lines(0, 0, 0, false, { '7. ' .. text(3, 30), '\t\t' .. text(4, 30) })
snap('insert lines')
vim.cmd('undo')
snap('undo')
vim.bo.formatlistpat = [[^\s*[-*]\s\+]]
snap('flp bullets')
vim.bo.formatlistpat = [[^\s*\d\+[\]:.)}\t ]\s*]]
snap('flp numbers')
vim.bo.tabstop = 4
snap('ts 4')
vim.bo.vartabstop = '2,6,3'
snap('vts')
vim.bo.vartabstop = ''
vim.wo.list = true
vim.wo.listchars = 'eol:$'
snap('list no tab')
vim.wo.listchars = 'tab:>-,eol:$'
snap('list tab')
vim.wo.list = false
vim.wo.showbreak = '>> '
vim.wo.breakindentopt = 'sbr,list:-1'
snap('sbr')
vim.wo.showbreak = ''
vim.wo.breakindentopt = 'column:9'
snap('column')
vim.wo.breakindentopt = 'list:-1'
snap('column off')
vim.cmd('hide enew')
api.nvim_buf_set_lines(0, 0, -1, false, lines)
vim.wo.breakindent = true
vim.bo.formatlistpat = [[^\s*\d\+\.\s\+]]
snap('second buffer')
end
local ok, err = pcall(run)
if not ok then result[#result + 1] = { label = 'error: ' .. tostring(err), rows = {}, heights = {} } end
local f = assert(io.open(out, 'w'))
f:write(vim.json.encode(result))
f:close()
vim.cmd('qa!')
"""


def code_problems():
    text = (ROOT / "crates" / "edit" / "src" / "value" / "indent.rs").read_text(encoding="utf-8")
    body = re.search(r"\n(?:pub )?(?:unsafe )?fn get_breakindent_win\(.*?\n\}\n", text, re.S)
    if not body:
        return ["get_breakindent_win not found in value/indent.rs"]
    if "vim_regcomp" in body.group(0):
        return ["get_breakindent_win compiles 'formatlistpat' per new line"]
    return []


def probe(binary, tmp, label, vimruntime):
    out = Path(tmp) / f"{label}.json"
    script = Path(tmp) / "probe.lua"
    script.write_text(PROBE, encoding="utf-8")
    env = lua_env()
    env["RS056_OUT"] = str(out)
    if vimruntime:
        env["VIMRUNTIME"] = vimruntime
    else:
        env.pop("VIMRUNTIME", None)
    proc = subprocess.run([binary, "--clean", "--headless", "-i", "NONE", "-n", "-S", str(script)],
                          env=env, capture_output=True, text=True, timeout=180, stdin=subprocess.DEVNULL)
    if not out.exists():
        raise SystemExit(f"FAIL: {label} wrote no result (exit {proc.returncode})\n{proc.stdout}{proc.stderr}")
    return proc.returncode, json.loads(out.read_text(encoding="utf-8"))


def main():
    rvi = sys.argv[1] if len(sys.argv) > 1 else "target/release/rvi"
    nvim = oracle_path()
    if not nvim:
        print("FAIL: official nvim not found in PATH", file=sys.stderr)
        return 1
    failed = False
    for problem in code_problems():
        print(f"RS-056 code: {problem}", file=sys.stderr)
        failed = True
    runtime = os.environ.get("VIMRUNTIME") or str(ROOT / "runtime")
    with tempfile.TemporaryDirectory(prefix="rs056-") as tmp:
        rc, got = probe(rvi, tmp, "rvi", runtime)
        _, ref = probe(nvim, tmp, "nvim", None)
    if rc != 0:
        print(f"RS-056: rvi exited {rc}", file=sys.stderr)
        failed = True
    if len(got) != len(ref):
        print(f"RS-056: {len(got)} snapshots vs {len(ref)}", file=sys.stderr)
        failed = True
    indented = 0
    for a, b in zip(got, ref):
        indented += sum(1 for row in b["rows"] if re.match(r"^\s+\S", row))
        if a["rows"] != b["rows"]:
            row = next(i for i, (x, y) in enumerate(zip(a["rows"], b["rows"])) if x != y)
            print(f"RS-056 MISMATCH {b['label']} row {row + 1}:\n  rvi  {a['rows'][row]!r}\n  nvim {b['rows'][row]!r}",
                  file=sys.stderr)
            failed = True
        elif a["heights"] != b["heights"]:
            print(f"RS-056 MISMATCH {b['label']}: text heights differ", file=sys.stderr)
            failed = True
    for snap in ref + got:
        if snap["label"].startswith("error"):
            print(f"RS-056: probe {snap['label']}", file=sys.stderr)
            failed = True
    if indented == 0:
        print("RS-056: nvim drew no indented continuation rows (probe broken)", file=sys.stderr)
        failed = True
    if failed:
        print("FAIL: breakindent_direct_parity")
        return 1
    print(f"PASS: breakindent_direct_parity ({len(ref)} snapshots)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
