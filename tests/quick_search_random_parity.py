#!/usr/bin/env python3
"""Every way to look for a random pattern in a few random lines finds the same as nvim.

A pattern can start with a character that belongs to the one before it: a joiner, a mark, a skin tone, the second
letter of a Hangul syllable. The engines step from one whole character to the next, so where a try failed before
it, they do not see such a start (#815, #816). Each quick way around them has to know that: the skip to the first
character, the blocks of :g and `/`, searchpair(). And a cut character at the end of a line is one with the
character before it, for strtrans(), byteidx() and their like as well.

The few characters of each case are drawn from those that change what a whole character is, with some that are no
text. quick_search_characters_parity.py has the long buffers.

usage: quick_search_random_parity.py [binary] [--seed N] [--cases N]
"""

import argparse
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local fn, api = vim.fn, vim.api
local seed, N = tonumber(vim.env.SEED), tonumber(vim.env.N)
local function rnd(n) seed = seed * 16807 % 2147483647 return math.floor(seed / 128) % n + 1 end
-- Not the kelvin sign and the long s: nvim looks behind the end of the line for them without regard to case.
local C = { 'a', 'X', 'k', 's', ' ', 'a', 'X', '\u{200d}', '\u{200d}', '\u{200c}', '\u{301}', '\u{903}', '\u{1f3fb}', '\u{1f468}', '\u{1f1e6}', '\u{1100}', '\u{1161}', '\u{11a8}', '\u{ac00}', '\u{627}', '\u{644}', '\u{64b}', '\u{600}', '\u{e9}', '\u{fe0f}' }
local ODD = { '\xc0\x80', '\xc1\xa1', '\xe0\x80\x80', '\x80', '\xe0\xa0', '\xff', '\xe0\x81\x98', '\xf0\x9f' }
local A = {}
local function chars(n, odd) local t = {} for i = 1, n do t[i] = odd and rnd(12) == 1 and ODD[rnd(#ODD)] or A[rnd(#A)] end return table.concat(t) end
local function pat()
  local p, r = chars(rnd(3)), rnd(16)
  if r <= 5 then return p end
  if r == 6 then return p .. '.' end if r == 7 then return '.' .. p end if r == 8 then return p .. '\\+' end if r == 9 then return p .. 'X*' end
  if r == 10 then return '[' .. p .. ']' .. chars(1) end if r == 11 then return p .. '\\|' .. chars(1) end if r == 12 then return '^' .. p end if r == 13 then return p .. '$' end
  if r == 14 then return '\\(' .. p .. '\\)' .. chars(1) .. '.' end if r == 15 then return '\\<' .. p end return p .. '\\zs' .. chars(1)
end
local out = assert(io.open(vim.env.OUT, 'w'))
vim.cmd('set nomore report=9999 shm=aoOtTWIcCqFSs nowrapscan noswapfile undolevels=100')
for i = 1, N do
  A = {} for a = 1, 1 + rnd(3) do A[a] = C[rnd(#C)] end
  local lines = {} for l = 1, 1 + rnd(5) do lines[l] = chars(rnd(8), true) end
  local p = pat() vim.o.regexpengine = rnd(3) - 1 vim.o.ignorecase = rnd(3) == 1
  api.nvim_buf_set_lines(0, 0, -1, true, lines)
  local r = {}
  local function add(k, v) r[#r + 1] = k .. '=' .. fn.strtrans(vim.inspect(v, { newline = '', indent = '' })) end
  local function try(k, f, ...) local ok, v = pcall(f, ...) add(k, ok and v or tostring(v):match('E%d+[^\n]*') or 'ERR') end
  local q = p:gsub('/', '\\/')
  for _, c in ipairs({ 'g', 'v' }) do vim.g.x = '' try(c, function() vim.cmd('silent! ' .. c .. '/' .. q .. '/let g:x .= line(".") . " "') return vim.g.x end) end
  try('s', function() return (api.nvim_exec2('silent! %s/' .. q .. '//gn', { output = true }).output:gsub('^Error.*(E%d+)', '%1')) end)
  try('sr', function() vim.cmd('silent! %s/' .. q .. '/<&>/g') local t = api.nvim_buf_get_lines(0, 0, -1, true) api.nvim_buf_set_lines(0, 0, -1, true, lines) return t end)
  for _, f in ipairs({ 'W', 'bW', 'eW', 'cW' }) do try('search' .. f, function() fn.cursor(f == 'bW' and #lines or 1, f == 'bW' and 99 or 1) local t = {} for _ = 1, 9 do local s = fn.searchpos(p, f) t[#t + 1] = s[1] .. ',' .. s[2] if s[1] == 0 or f == 'cW' then break end end return table.concat(t, ' ') end) end
  try('mbl', function() return vim.tbl_map(function(m) return m.lnum .. ',' .. m.byteidx .. ',' .. m.text end, fn.matchbufline('%', p, 1, '$')) end)
  try('match', function() local t = {} for _, l in ipairs(lines) do for c = 0, 3 do t[#t + 1] = fn.match(l, p, c) t[#t + 1] = fn.matchend(l, p, c) end end return table.concat(t, ' ') end)
  try('sub', function() return vim.tbl_map(function(l) return fn.substitute(l, p, '<&>', 'g') end, lines) end)
  try('split', function() return fn.split(lines[1], p, 1) end)
  try('count', function() return { fn.count(lines[1], p), fn.count(lines[2], p, 1), fn.stridx(lines[1], p) } end)
  try('sc', function() fn.cursor(1, 1) local s = fn.searchcount({ pattern = p, maxcount = 0, timeout = 0 }) return { s.current, s.total, s.exact_match } end)
  try('pair', function() local a, b = chars(1), chars(1) local t = {} for l = 1, #lines do for _, f in ipairs({ 'nW', 'nbW', 'ncW' }) do fn.cursor(l, 3) t[#t + 1] = table.concat(fn.searchpairpos(a, '', b, f), ',') end end return table.concat(t, ' ') end)
  try('re', function() local x = vim.regex(p) return { { x:match_str(lines[1]) }, { x:match_line(0, 1) } } end)
  try('syn', function() vim.cmd('syntax clear | syntax match Error /' .. q .. '/') local t = {} for l = 1, #lines do for c = 1, #lines[l] do t[#t + 1] = fn.synID(l, c, 1) > 0 and 1 or 0 end end vim.cmd('syntax clear') return table.concat(t) end)
  out:write(('#%d %s re=%d ic=%s lines=%s\t'):format(i, fn.strtrans(p), vim.o.regexpengine, tostring(vim.o.ignorecase), fn.strtrans(table.concat(lines, '|'))), table.concat(r, '\t'), '\n')
end
out:close() vim.cmd('qa!')
"""

# What a cut character counts for, at the end of a line and before a letter.
CUT = r"""
local fn, out = vim.fn, {}
for _, before in ipairs({ '', 'a', '\u{600}', '\u{200d}', '\u{1f468}\u{200d}', '\u{e9}', '\u{644}', '\u{1100}' }) do
  for _, cut in ipairs({ '\xe0\xa0', '\xe0', '\xf0\x9f\x91', '\xc3', '\x80', '\xff', '\xe0\xa0z', '\xc3z', '\xc0\x80', '\u{301}' }) do
    local s, r = before .. cut, {}
    for _, name in ipairs({ 'strtrans', 'strlen', 'strchars', 'strcharlen', 'tolower', 'toupper', 'reverse' }) do r[#r + 1] = name .. ' ' .. fn.strtrans(fn[name](s)) end
    for i = 0, #s do
      for _, name in ipairs({ 'byteidx', 'byteidxcomp', 'charidx', 'utf16idx', 'strgetchar' }) do r[#r + 1] = name .. i .. ' ' .. fn[name](s, i) end
      r[#r + 1] = 'strcharpart' .. i .. ' ' .. vim.inspect(fn.strcharpart(s, i, 1, 1)) .. ' ' .. vim.inspect(fn.strcharpart(s, i, 1))
    end
    out[#out + 1] = vim.inspect(s) .. '\t' .. table.concat(r, '\t')
  end
end
-- The answer does not depend on a run before it that disregarded case.
vim.o.regexpengine = 1
for i = 0, 5 do vim.o.ignorecase = i % 2 == 1 out[#out + 1] = 'run ' .. i .. '\t' .. fn.match('\xc0\x80\u{fe0f}s\u{fe0f}\u{fe0f}s', '\\<\u{fe0f}ss') end
local file = io.open(vim.env.OUT, 'w') file:write(table.concat(out, '\n'), '\n') file:close() vim.cmd('qa!')
"""


def run(binary: str, script: str, more: dict[str, str]) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "t.lua").write_text(script)
        out = home / "out"
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua"], cwd=home,
            env=editor_env(binary, home, OUT=str(out), **more),
            stdin=subprocess.DEVNULL, capture_output=True, text=True, errors="replace", timeout=600,
        )  # fmt: skip
        assert out.exists() and done.returncode == 0, f"{binary}: exit {done.returncode}: {done.stderr[-900:]}"
        return out.read_bytes().decode("latin-1").split("\n")[:-1]


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", nargs="?", default="build/reovim/bin/nvim")
    parser.add_argument("--seed", type=int, default=4711)
    parser.add_argument("--cases", type=int, default=12000)
    args = parser.parse_args()
    rvim, more = str(Path(args.binary).resolve()), {"SEED": str(args.seed), "N": str(args.cases)}
    count = bad = 0
    with ThreadPoolExecutor(2) as pool:
        for script in (CUT, SCRIPT):
            got, want = pool.map(lambda binary: run(binary, script, more), (rvim, str(oracle_path())))
            assert len(got) == len(want), (len(got), len(want))
            count += len(want)
            for mine, theirs in zip(got, want):
                if mine != theirs:
                    bad += 1
                    a, b = mine.split("\t"), theirs.split("\t")
                    if bad <= 20:
                        print(f"FAIL {ascii(b[0])}")
                        for ours, other in [pair for pair in zip(a[1:], b[1:]) if pair[0] != pair[1]][:3]:
                            print(f"   rvim {ascii(ours)[:300]}\n   nvim {ascii(other)[:300]}")
    assert count >= args.cases, count
    print(f"random patterns in random lines: {count} cases, {bad} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
