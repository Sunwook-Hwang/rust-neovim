#!/usr/bin/env python3
"""RS-066: the completion popup narrows the previous match set when the leader grows.

1. Code check: `reovim_ins_compl_build_pum` consults the previous filter
   (`LAST_PUM_FILTER`) instead of re-testing every match on each typed character.
2. Parity with nvim: after every typed key, `complete_info()` items (with their
   `match` flags) and `selected` must equal nvim's for:
   - keyword completion over 3000 words, typing, backspace, typing again;
   - 'ignorecase', and 'ignorecase' + 'smartcase' with an uppercase key;
   - 'completeopt' fuzzy;
   - a 'complete' source limit (`.^40`), where the per-source cap decides membership;
   - a 'completefunc' that adds new words as the leader grows (refresh always).

Usage: pum_narrow_filter_parity.py [RVI_BINARY]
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
local out = os.getenv('RS066_OUT')
local syl = { 'fo', 'Fo', 'ba', 'bA', 'qu', 'xo', 'ob', 'ar' }
local words = {}
for i = 0, 2999 do
  local w = syl[i % 8 + 1] .. syl[(i * 3 + 1) % 8 + 1] .. syl[(i * 5 + 2) % 8 + 1] .. tostring(i % 37)
  words[#words + 1] = w
end
local lines = {}
for i = 1, #words, 10 do lines[#lines + 1] = table.concat(words, ' ', i, math.min(i + 9, #words)) end
_G.rs066_func = function(findstart, base)
  if findstart == 1 then
    local col = vim.fn.col('.') - 1
    local line = vim.fn.getline('.')
    while col > 0 and line:sub(col, col):match('%w') do col = col - 1 end
    return col
  end
  local res = {}
  for i = 1, 60 do res[#res + 1] = base .. string.char(97 + i % 26) .. tostring(i) end
  for i = 1, 40 do res[#res + 1] = 'fo' .. tostring(i) .. base end
  return { words = res, refresh = 'always' }
end
local cases = {
  { 'plain', 'menu,menuone,noselect', false, false, '.', '<C-n>', 'foba<BS><BS>Fobaqu' },
  { 'select', 'menu,menuone', false, false, '.', '<C-n>', 'fobax<BS><BS><BS>ba' },
  { 'ic', 'menu,menuone,noselect', true, false, '.', '<C-n>', 'fobA<BS>qux' },
  { 'ic_scs', 'menu,menuone,noselect', true, true, '.', '<C-n>', 'foFoba<BS><BS>ob' },
  { 'fuzzy', 'menu,menuone,noselect,fuzzy', false, false, '.', '<C-n>', 'fbq<BS>x' },
  { 'limit', 'menu,menuone,noselect', false, false, '.^40', '<C-n>', 'fobaq<BS><BS>F' },
  { 'func', 'menu,menuone,noselect', false, false, '.', '<C-x><C-u>', 'fob<BS>q' },
}
local result = {}
local snaps
_G.rs066_cap = function()
  local info = vim.fn.complete_info({ 'items', 'selected', 'matches' })
  local items = {}
  for _, it in ipairs(info.items or {}) do items[#items + 1] = it.word .. (it.match and '+' or '-') end
  snaps[#snaps + 1] = { selected = info.selected, items = items }
end
local cap = '<Cmd>lua _G.rs066_cap()<CR>'
for _, c in ipairs(cases) do
  vim.cmd('enew!')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.o.completeopt, vim.o.ignorecase, vim.o.smartcase, vim.o.complete = c[2], c[3], c[4], c[5]
  vim.bo.completefunc = 'v:lua.rs066_func'
  snaps = {}
  local keys = 'Go' .. c[6] .. cap
  local i = 1
  while i <= #c[7] do
    local key = c[7]:match('^<[^>]+>', i) or c[7]:sub(i, i)
    keys = keys .. key .. cap
    i = i + #key
  end
  vim.api.nvim_feedkeys(vim.api.nvim_replace_termcodes(keys .. '<C-e><Esc>', true, false, true), 'nx', false)
  result[c[1]] = snaps
end
local f = assert(io.open(out, 'w'))
f:write(vim.json.encode(result))
f:close()
vim.cmd('qa!')
"""


def code_problems():
    text = (ROOT / "crates" / "edit" / "src" / "input" / "complete.rs").read_text(encoding="utf-8")
    body = (
        re.search(r"export!\((?:safe )?reovim_ins_compl_build_pum,.*?\n\}\);\n", text, re.S)
        or re.search(r"\nfn ins_compl_build_pum\(.*?\n\}\n", text, re.S)
    )
    if not body or "LAST_PUM_FILTER" not in body.group(0):
        return ["build_pum re-tests every match on each typed character (no previous-filter narrowing)"]
    return []


def probe(binary, tmp, label, vimruntime):
    out = Path(tmp) / f"{label}.json"
    script = Path(tmp) / "probe.lua"
    script.write_text(PROBE, encoding="utf-8")
    env = lua_env()
    env["RS066_OUT"] = str(out)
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
        print(f"RS-066 code: {problem}", file=sys.stderr)
        failed = True
    runtime = os.environ.get("VIMRUNTIME") or str(ROOT / "runtime")
    with tempfile.TemporaryDirectory(prefix="rs066-") as tmp:
        rc, got = probe(rvi, tmp, "rvi", runtime)
        _, ref = probe(nvim, tmp, "nvim", None)
    if rc != 0:
        print(f"RS-066: rvi exited {rc}", file=sys.stderr)
        failed = True
    snaps = 0
    for case in sorted(ref):
        a, b = got.get(case, []), ref[case]
        snaps += len(b)
        if not b or not any(s["items"] for s in b):
            print(f"RS-066 {case}: nvim produced no completion items (probe broken)", file=sys.stderr)
            failed = True
        for step, (x, y) in enumerate(zip(a, b)):
            if x != y:
                diff = next((i for i, (p, q) in enumerate(zip(x["items"], y["items"])) if p != q), None)
                print(f"RS-066 MISMATCH {case} step {step}: selected {x['selected']} vs {y['selected']}, "
                      f"counts {len(x['items'])} vs {len(y['items'])}, first diff item {diff}: "
                      f"{x['items'][diff] if diff is not None else ''} vs {y['items'][diff] if diff is not None else ''}",
                      file=sys.stderr)
                failed = True
                break
        if len(a) != len(b):
            print(f"RS-066 {case}: {len(a)} snapshots vs {len(b)}", file=sys.stderr)
            failed = True
    print(f"{len(ref)} cases, {snaps} snapshots", file=sys.stderr)
    if failed:
        print("FAIL: pum_narrow_filter_parity")
        return 1
    print(f"PASS: pum_narrow_filter_parity ({len(ref)} cases, {snaps} snapshots)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
