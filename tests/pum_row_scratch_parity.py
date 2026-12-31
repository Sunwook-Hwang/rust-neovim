#!/usr/bin/env python3
"""RS-134: popup menu redraw draws each visible row without per-row allocations.

1. Code check: `pum_redraw` draws a printable-ASCII segment without
   `reovim_transstr`, `text_attrs` fills a reused buffer instead of
   `reovim_xmalloc` per row, and it does not re-run the fuzzy match with
   positions for a row it already matched against the same leader.
2. Parity with nvim: after every key, the screen cells of the popup
   (`screenstring()`, and `screenattr()` mapped to first-seen order so the two
   editors' attribute ids compare) plus `pum_getpos()` must equal nvim's for:
   - fuzzy and prefix match highlighting ('completeopt' fuzzy on and off);
   - items with a control character, a tab, wide characters and a combining mark;
   - truncation with 'pummaxwidth', and an item with a `kind` and a `menu`;
   - scrolling with <C-n>/<C-p> past the popup height;
   - 'rightleft'.

Usage: pum_row_scratch_parity.py [RVI_BINARY] (or --bin BINARY, or RVIM_BIN)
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
local out = os.getenv('RS134_OUT')
vim.o.columns, vim.o.lines = 80, 24
vim.api.nvim_set_hl(0, 'Pmenu', { fg = 'white', bg = 'darkblue' })
vim.api.nvim_set_hl(0, 'PmenuSel', { fg = 'black', bg = 'yellow' })
vim.api.nvim_set_hl(0, 'PmenuMatch', { fg = 'red', bg = 'darkblue', bold = true })
vim.api.nvim_set_hl(0, 'PmenuMatchSel', { fg = 'red', bg = 'yellow', bold = true })
vim.api.nvim_set_hl(0, 'PmenuKind', { fg = 'green', bg = 'darkblue' })
vim.api.nvim_set_hl(0, 'PmenuExtra', { fg = 'gray', bg = 'darkblue' })
local items = {
  { word = 'abcdef' }, { word = 'a\001bc_ctrl' }, { word = 'axbxc\ttab' },
  { word = 'ab한글c' }, { word = 'abe\204\129cc' },
  { word = 'abc_with_kind', kind = 'Function', menu = '[LSP]' },
  { word = 'abc_' .. string.rep('long', 12) },
}
for i = 1, 30 do items[#items + 1] = { word = string.format('abc%02d_item', i), kind = (i % 2 == 0) and 'Var' or '' } end
_G.rs134_open = function() vim.fn.complete(vim.fn.col('.') - #vim.fn.getline('.'):sub(1, vim.fn.col('.') - 1):match('%w*$'), items) return '' end
local snaps
_G.rs134_cap = function()
  local p = vim.fn.pum_getpos()
  local snap = { pos = p, rows = {} }
  if p.row then
    local ids, n = {}, 0
    for r = p.row + 1, p.row + p.height do
      local s, a = {}, {}
      for c = p.col + 1, p.col + p.width + (p.scrollbar and 1 or 0) do
        s[#s + 1] = vim.fn.screenstring(r, c)
        local id = vim.fn.screenattr(r, c)
        if not ids[id] then n = n + 1; ids[id] = n end
        a[#a + 1] = ids[id]
      end
      snap.rows[#snap.rows + 1] = table.concat(s) .. '|' .. table.concat(a, ',')
    end
  end
  snaps[#snaps + 1] = snap
  return ''
end
vim.keymap.set('i', '<F5>', '<C-R>=v:lua.rs134_open()<CR>')
vim.keymap.set('i', '<F6>', '<C-R>=v:lua.rs134_cap()<CR>')
local cases = {
  { 'fuzzy', 'menu,menuone,noselect,fuzzy', 0, false, 'ab<F5><F6>c<F6><C-n><F6><C-n><F6><C-n><F6>x<F6>' },
  { 'prefix', 'menu,menuone,noselect', 0, false, 'ab<F5><F6>c<F6><C-n><F6><C-n><F6><C-n><F6><C-n><F6>' },
  { 'scroll', 'menu,menuone', 0, false, 'abc<F5><F6>' .. string.rep('<C-n><F6>', 14) .. '<C-p><F6><C-p><F6>' },
  { 'maxwidth', 'menu,menuone,noselect,fuzzy', 14, false, 'ab<F5><F6><C-n><F6><C-n><F6>' },
  { 'rightleft', 'menu,menuone,noselect', 0, true, 'ab<F5><F6><C-n><F6><C-n><F6>' },
}
local result = {}
for _, c in ipairs(cases) do
  vim.cmd('enew!')
  vim.o.completeopt, vim.o.pummaxwidth = c[2], c[3]
  vim.wo.rightleft = c[4]
  snaps = {}
  vim.api.nvim_feedkeys(vim.api.nvim_replace_termcodes('i' .. c[5] .. '<C-e><Esc>', true, false, true), 'tx', false)
  result[c[1]] = snaps
end
local f = assert(io.open(out, 'w'))
f:write(vim.json.encode(result))
f:close()
vim.cmd('qa!')
"""


def code_problems():
    text = (ROOT / "crates" / "ui" / "src" / "popupmenu.rs").read_text(encoding="utf-8")
    problems = []
    attrs = re.search(r"(?:unsafe )?fn text_attrs\(.*?\n\}\n", text, re.S)
    if not attrs or "reovim_xmalloc" in attrs.group(0):
        problems.append("text_attrs allocates an attr array for every drawn row")
    if not re.search(r"fn (?:printable_ascii|translate_segment_with)\(", text):
        problems.append("pum_redraw runs reovim_transstr (an allocation) for every drawn segment")
    if not attrs or "reovim_fuzzy_match_str_with_pos" in attrs.group(0):
        problems.append("text_attrs re-runs the fuzzy match with positions for every row on every redraw")
    return problems


def probe(binary, tmp, label, vimruntime):
    out = Path(tmp) / f"{label}.json"
    script = Path(tmp) / "probe.lua"
    script.write_text(PROBE, encoding="utf-8")
    env = lua_env()
    env["RS134_OUT"] = str(out)
    if vimruntime:
        env["VIMRUNTIME"] = vimruntime
    else:
        env.pop("VIMRUNTIME", None)
    proc = subprocess.run([binary, "--clean", "--headless", "-i", "NONE", "-n", "-S", str(script)],
                          env=env, capture_output=True, text=True, timeout=120, stdin=subprocess.DEVNULL)
    if not out.exists():
        raise SystemExit(f"FAIL: {label} wrote no result (exit {proc.returncode})\n{proc.stdout}{proc.stderr}")
    return proc.returncode, json.loads(out.read_text(encoding="utf-8"))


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
    for problem in code_problems():
        print(f"RS-134 code: {problem}", file=sys.stderr)
        failed = True
    runtime = os.environ.get("VIMRUNTIME") or str(ROOT / "runtime")
    with tempfile.TemporaryDirectory(prefix="rs134-") as tmp:
        rc, got = probe(rvi, tmp, "rvi", runtime)
        _, ref = probe(nvim, tmp, "nvim", None)
    if rc != 0:
        print(f"RS-134: rvi exited {rc}", file=sys.stderr)
        failed = True
    snaps = 0
    for case in sorted(ref):
        a, b = got.get(case, []), ref[case]
        snaps += len(b)
        if not b or not any(s["rows"] for s in b):
            print(f"RS-134 {case}: nvim drew no popup rows (probe broken)", file=sys.stderr)
            failed = True
        for step, (x, y) in enumerate(zip(a, b)):
            if x != y:
                diff = next((i for i, (p, q) in enumerate(zip(x["rows"], y["rows"])) if p != q), None)
                print(f"RS-134 MISMATCH {case} step {step}: pos {x['pos']} vs {y['pos']}\n"
                      f"  row {diff}: {x['rows'][diff] if diff is not None else ''!r}\n"
                      f"       vs {y['rows'][diff] if diff is not None else ''!r}", file=sys.stderr)
                failed = True
                break
        if len(a) != len(b):
            print(f"RS-134 {case}: {len(a)} snapshots vs {len(b)}", file=sys.stderr)
            failed = True
    print(f"{len(ref)} cases, {snaps} snapshots", file=sys.stderr)
    if failed:
        print("FAIL: pum_row_scratch_parity")
        return 1
    print(f"PASS: pum_row_scratch_parity ({len(ref)} cases, {snaps} snapshots)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
