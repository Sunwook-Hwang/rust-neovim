#!/usr/bin/env python3
"""RS-066 slice 2: fuzzy completion re-scores only the matches that can still match,
and the popup array is reused across rebuilds.

1. Code check: `reovim_set_fuzzy_score` consults the previous scoring
   (`LAST_FUZZY_SCORE`) so a longer leader skips entries that already failed, and
   `reovim_ins_compl_build_pum` takes its array from the reused buffer instead of
   allocating a fresh one per typed character.
2. Parity with nvim: after every typed key, `complete_info()` items in popup order
   (with their `match` flags) and `selected` must equal nvim's, all with
   'completeopt' fuzzy, for:
   - noselect and select, typing, backspace, typing again;
   - 'ignorecase' + 'smartcase' with an uppercase key;
   - longest, and nosort;
   - a 'completefunc' that adds new words as the leader grows (refresh always).

Usage: pum_fuzzy_rescore_parity.py [RVI_BINARY] (or --bin BINARY, or RVIM_BIN)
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
from _nvim_oracle import pinned_nvim  # noqa: E402

PROBE = r"""
local out = os.getenv('RS066B_OUT')
local syl = { 'fo', 'Fo', 'ba', 'bA', 'qu', 'xo', 'ob', 'ar' }
local words = {}
for i = 0, 2999 do
  local w = syl[i % 8 + 1] .. syl[(i * 3 + 1) % 8 + 1] .. syl[(i * 5 + 2) % 8 + 1] .. tostring(i % 37)
  words[#words + 1] = w
end
local lines = {}
for i = 1, #words, 10 do lines[#lines + 1] = table.concat(words, ' ', i, math.min(i + 9, #words)) end
_G.rs066b_func = function(findstart, base)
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
  { 'noselect', 'menu,menuone,noselect,fuzzy', false, false, '.', '<C-n>', 'fbq1<BS><BS>xo3' },
  { 'select', 'menu,menuone,fuzzy', false, false, '.', '<C-n>', 'oba<BS>qx2<BS>' },
  { 'ic_scs', 'menu,menuone,noselect,fuzzy', true, true, '.', '<C-n>', 'fbA<BS>Aq1' },
  { 'longest', 'menu,menuone,longest,fuzzy', false, false, '.', '<C-n>', 'qxo<BS>b' },
  { 'nosort', 'menu,menuone,noselect,fuzzy,nosort', false, false, '.', '<C-n>', 'xfa<BS>o1' },
  { 'func', 'menu,menuone,noselect,fuzzy', false, false, '.', '<C-x><C-u>', 'fb<BS>q2' },
}
local result = {}
local snaps
_G.rs066b_cap = function()
  local info = vim.fn.complete_info({ 'items', 'selected', 'matches' })
  local items = {}
  for _, it in ipairs(info.items or {}) do items[#items + 1] = it.word .. (it.match and '+' or '-') end
  snaps[#snaps + 1] = { selected = info.selected, items = items }
end
local cap = '<Cmd>lua _G.rs066b_cap()<CR>'
for _, c in ipairs(cases) do
  vim.cmd('enew!')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.o.completeopt, vim.o.ignorecase, vim.o.smartcase, vim.o.complete = c[2], c[3], c[4], c[5]
  vim.bo.completefunc = 'v:lua.rs066b_func'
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
    problems = []
    score = (
        re.search(r"export!\((?:safe )?reovim_set_fuzzy_score,.*?\n\}\);\n", text, re.S)
        or re.search(r"\nfn set_fuzzy_score\(.*?\n\}\n", text, re.S)
    )
    if not score or "LAST_FUZZY_SCORE" not in score.group(0):
        problems.append("set_fuzzy_score re-scores every match on each typed character")
    build = (
        re.search(r"export!\((?:safe )?reovim_ins_compl_build_pum,.*?\n\}\);\n", text, re.S)
        or re.search(r"\nfn ins_compl_build_pum\(.*?\n\}\n", text, re.S)
    )
    if not build or "PopupItem>()).cast::<PopupItem>()" in build.group(0):
        problems.append("build_pum allocates a fresh popup array on each rebuild")
    return problems


def probe(binary, tmp, label, vimruntime):
    out = Path(tmp) / f"{label}.json"
    script = Path(tmp) / "probe.lua"
    script.write_text(PROBE, encoding="utf-8")
    env = lua_env()
    env["RS066B_OUT"] = str(out)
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
    args = sys.argv[1:]
    if args[:1] == ["--bin"]:
        args = args[1:]
    rvi = args[0] if args else os.environ.get("RVIM_BIN") or "target/release/rvi"
    rvi = str(Path(rvi).resolve())
    nvim = str(pinned_nvim())
    failed = False
    for problem in code_problems():
        print(f"RS-066b code: {problem}", file=sys.stderr)
        failed = True
    runtime = os.environ.get("VIMRUNTIME") or str(ROOT / "runtime")
    with tempfile.TemporaryDirectory(prefix="rs066b-") as tmp:
        rc, got = probe(rvi, tmp, "rvi", runtime)
        _, ref = probe(nvim, tmp, "nvim", None)
    if rc != 0:
        print(f"RS-066b: rvi exited {rc}", file=sys.stderr)
        failed = True
    snaps = 0
    for case in sorted(ref):
        a, b = got.get(case, []), ref[case]
        snaps += len(b)
        if not b or not any(s["items"] for s in b):
            print(f"RS-066b {case}: nvim produced no completion items (probe broken)", file=sys.stderr)
            failed = True
        for step, (x, y) in enumerate(zip(a, b)):
            if x != y:
                diff = next((i for i, (p, q) in enumerate(zip(x["items"], y["items"])) if p != q), None)
                print(f"RS-066b MISMATCH {case} step {step}: selected {x['selected']} vs {y['selected']}, "
                      f"counts {len(x['items'])} vs {len(y['items'])}, first diff item {diff}: "
                      f"{x['items'][diff] if diff is not None else ''} vs {y['items'][diff] if diff is not None else ''}",
                      file=sys.stderr)
                failed = True
                break
        if len(a) != len(b):
            print(f"RS-066b {case}: {len(a)} snapshots vs {len(b)}", file=sys.stderr)
            failed = True
    print(f"{len(ref)} cases, {snaps} snapshots", file=sys.stderr)
    if failed:
        print("FAIL: pum_fuzzy_rescore_parity")
        return 1
    print(f"PASS: pum_fuzzy_rescore_parity ({len(ref)} cases, {snaps} snapshots)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
