#!/usr/bin/env python3
"""RS-056: 'breakindent' with briopt=list:N compiles 'formatlistpattern' once per value, not per line.

1. Parity: wrapped list lines get the same continuation column as nvim (screenpos of the
   first character on the second screen row) for briopt list:-1, list:2 and no list, before
   and after changing 'formatlistpattern'.
2. Counter: redrawing 120 wrapped list lines 5 times compiles the pattern at most once per (pattern value) state, <= 4 here
   (`RVI_BRI_STATS_PATH`); compiling per new line does one per line.
3. A warm compiled pattern must follow 'cpoptions' l, 'regexpengine', and the last substitution.
"""

import json, os, subprocess, sys, tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]

PROBE = r"""
local out = {}
vim.o.columns, vim.o.lines = 60, 40
vim.wo.wrap, vim.wo.breakindent = true, true
local lines = {}
for i = 1, 120 do
  local head = (i % 3 == 0) and ('  ' .. i .. '. ') or ((i % 3 == 1) and '  - ' or '    * ')
  lines[i] = head .. string.rep('word' .. i .. ' ', 14)
end
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
local function probe(tag)
  for top = 1, 105, 35 do
    vim.cmd('normal! ' .. top .. 'Gzt')
    vim.cmd('redraw!')
    for l = top, top + 4 do
      local text = vim.fn.getline(l)
      local col = 0
      for c = 1, #text do
        local p = vim.fn.screenpos(0, l, c)
        local p1 = vim.fn.screenpos(0, l, 1)
        if p.row > p1.row then col = p.col break end
      end
      out[#out + 1] = tag .. ':' .. l .. ':' .. col
    end
  end
end
for _, opt in ipairs({ 'list:-1', 'list:2', 'shift:1' }) do
  vim.wo.breakindentopt = opt
  vim.bo.formatlistpat = [[^\s*\d\+\.\s\+\|^\s*[-*+]\s\+]]
  probe(opt)
  vim.bo.formatlistpat = [[^\s*[-*]\s\+]]
  probe(opt .. '/flp2')
end
io.write('JSON:' .. vim.json.encode(out) .. '\n')
"""

OPTION_PROBE = r"""
vim.o.columns, vim.o.lines = 60, 40
vim.wo.wrap, vim.wo.linebreak, vim.wo.breakindent = true, false, true
vim.wo.breakindentopt = 'min:5,list:-1'
vim.o.showbreak = '>'
vim.bo.tabstop = 4
vim.bo.formatlistpat = [[^[\t]CD\s\+]]
local function indent(suffix, replacement)
  local head = replacement and 'X ' or '\tCD '
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {head .. ('wide 한글 é '):rep(15) .. suffix})
  if replacement then vim.cmd('s/^X/' .. replacement .. '/') end
  vim.api.nvim_win_set_cursor(0, {1, 0})
  vim.cmd('redraw!')
  local w = vim.fn.getwininfo(vim.api.nvim_get_current_win())[1]
  local col = 0
  while col < w.width and vim.fn.screenstring(w.winrow + 1, w.wincol + col) == ' ' do
    col = col + 1
  end
  return col
end
local cpo = vim.o.cpoptions:gsub('l', '')
vim.o.cpoptions = cpo
local warm = indent('')
vim.o.cpoptions = cpo .. 'l'
local legacy = indent('끝')
vim.o.cpoptions = cpo
local out = {cpo = {warm, legacy, indent('마침')}, engine = {}}

-- The old engine accepts this column atom. The NFA engine rejects it.
vim.bo.formatlistpat = [[\%2147483647c]]
for _, engine in ipairs({1, 2, 1}) do
  vim.o.regexpengine = engine
  local ok, result = pcall(indent, tostring(engine))
  out.engine[#out.engine + 1] = ok and result or tostring(result):match('E%d+')
end

indent('', 'foo')
vim.bo.formatlistpat = [[^~\s\+]]
out.replacement = {indent('', 'foo'), indent('', 'long'), indent('', 'foo')}
io.write('JSON:' .. vim.json.encode(out) .. '\n')
"""


def run(bin_path, tmp, env, lua=PROBE):
    probe = os.path.join(tmp, "probe.lua")
    with open(probe, "w") as f:
        f.write(lua)
    res = subprocess.run([bin_path, "--clean", "--headless", "-n", "-i", "NONE", "-c", f"luafile {probe}", "+qa!"],
                         capture_output=True, text=True, timeout=60, env=env)
    for line in (res.stdout + res.stderr).splitlines():
        if line.startswith("JSON:"):
            return json.loads(line[5:])
    raise RuntimeError(f"{bin_path}: no JSON\n{res.stdout}\n{res.stderr}")


def main():
    rvi = sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim"
    nvim = os.environ.get("NVIM_ORACLE") or oracle_path()
    if nvim and os.path.realpath(nvim) == os.path.realpath(rvi):
        nvim = None
    with tempfile.TemporaryDirectory(prefix="rs056-") as tmp:
        stats = os.path.join(tmp, "stats.json")
        env = editor_env(rvi, RVI_BRI_STATS_PATH=stats)
        if not os.environ.get("VIMRUNTIME"):
            env["VIMRUNTIME"] = str(ROOT / "runtime")
        got = run(rvi, tmp, env)
        assert any(not x.endswith(":0") for x in got), "probe saw no wrapped rows"
        if nvim:
            want = run(nvim, tmp, editor_env(nvim))
            diff = [(a, b) for a, b in zip(got, want) if a != b]
            assert got == want, f"breakindent columns differ from nvim: {diff[:6]}"
        print(f"breakindent_list_parity: {len(got)} wrapped-row columns match{' nvim' if nvim else ''}")
        with open(stats) as f:
            compiles = json.load(f)["flp_compiles"]
        # two list settings x two 'formatlistpattern' values -> at most 4 distinct (option, pattern) states
        assert compiles <= 4, f"flp_compiles={compiles} (expected <= 4: once per pattern value, not per line)"
        print(f"breakindent_list_parity: flp_compiles={compiles}")

        got = run(rvi, tmp, env, OPTION_PROBE)
        expected = {"cpo": [7, 4, 7], "engine": [4, "E951", 4], "replacement": [4, 5, 4]}
        if nvim:
            want = run(nvim, tmp, editor_env(nvim), OPTION_PROBE)
            assert want == expected, want
        assert got == expected, f"breakindent with changed regex options: {got} != {expected}"


if __name__ == "__main__":
    main()
