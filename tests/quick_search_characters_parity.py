#!/usr/bin/env python3
"""Every way to look for a text finds it at the same places as nvim, whatever characters stand around it.

rvim has quick ways around the regex engines: `:s` of a plain text, searchpair() of two single characters, blocks
of lines looked through at once for `/`, `:g`, `:vimgrep` and searchcount(), and filters that skip a line. Each
had its own idea of what a character is. The two engines of nvim do not agree on it either: 'regexpengine' 1 ends
no match before a character that continues the cluster (a joiner, a skin tone), 2 only none before a composing one,
and only 2 reads an overlong form as its character (#855, #856, #857, #858). A text that starts with a letter is
found by the letter first, which an overlong form is not (#859), and one with a joiner matches also where another
mark stands between the letter and the joiner (#860).

Lines with such characters before, behind and inside of a text, at the start and at the end of the line, stand in
a buffer that is long enough for the blocks, as a small file and in the store of large files. Each way runs with
both engines and the automatic one, with and without 'ignorecase' and 'arabicshape'.

usage: quick_search_characters_parity.py [binary]
"""

import json
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local api, fn, out = vim.api, vim.fn, {}
vim.cmd('set fileencodings= noswapfile nomore report=99999 shortmess=aoOtTWIcCqFSs nowrapscan nofsync')
vim.o.lines, vim.o.columns = 60, 100
local PAD = tonumber(vim.env.PAD)
local marks = {
  '\u{200d}', '\u{200c}', '\u{301}', '\u{903}', '\u{1f3fb}', '\u{fe0f}', '\u{20dd}', '\u{627}', '\u{644}\u{627}', '\u{64b}', '\u{600}', '\u{1100}', '\u{1161}',
  '\u{ad}', '\u{e9}', '\u{d55c}', '\u{1f468}', '\u{1f1e6}', '\u{212a}', '\u{17f}', '\x80', '\xbf', '\xc3', '\xe0\xa0', '\xf0\x9f\x91', '\xff', '\xcc\xe0', '',
}
-- The overlong forms of a NUL, which ends a line for engine 2 (#896).
vim.list_extend(marks, { '\xc0\x80', '\xe0\x80\x80', '\xf0\x80\x80\x80', '\xf8\x80\x80\x80\x80' })
local function overlong(c, n)
  local b = c:byte()
  if n == 2 then return string.char(0xc0 + math.floor(b / 64), 0x80 + b % 64) end
  if n == 3 then return string.char(0xe0, 0x80 + math.floor(b / 64), 0x80 + b % 64) end
  if n == 4 then return string.char(0xf0, 0x80, 0x80 + math.floor(b / 64), 0x80 + b % 64) end
  return string.char(0xf8, 0x80, 0x80, 0x80 + math.floor(b / 64), 0x80 + b % 64)
end
local lines
local function build(text)
  lines = {}
  for i = 1, PAD do lines[i] = 'nothing to see' end
  local function add(l) lines[#lines + 1] = l end
  local up = text:upper()
  for _, m in ipairs(marks) do
    add(text .. m) add(m .. text) add('q ' .. text .. m .. ' q') add('q' .. m .. text .. 'q') add(text .. m .. text .. ' ' .. text) add(up .. m .. up)
    if #text > 1 then add('q' .. text:sub(1, 1) .. m .. text:sub(2) .. ' ' .. text .. m) end
  end
  for n = 2, 5 do
    add(overlong(text:sub(1, 1), n) .. text:sub(2)) add(text:sub(1, -2) .. overlong(text:sub(-1), n)) add('q ' .. text:sub(1, -2) .. overlong(text:sub(-1), n) .. text .. ' q')
    add((text:gsub('.', function(c) return overlong(c, n) end))) add(text .. overlong(text:sub(1, 1), n)) add(overlong(text:sub(1, 1), n) .. '\u{301}' .. text)
  end
  add('o\u{212a} \u{212a}o') add('i\u{17f} \u{17f}i') add('')
  for _ = 1, PAD do add('nothing to see') end
  fn.writefile(lines, 'text')
end
local function walk(step)
  local at = {}
  for _ = 1, 3000 do local p = step() if not p then break end at[#at + 1] = p end
  return at
end
local function positions(f) return walk(function() local p = f() return p[1] ~= 0 and table.concat(p, ',') or nil end) end
local function changed(command)
  vim.cmd('silent! ' .. command)
  local t = {}
  for i, l in ipairs(api.nvim_buf_get_lines(0, 0, -1, false)) do if l ~= lines[i] then t[#t + 1] = i .. ':' .. l end end
  vim.cmd('silent! undo')
  return t
end
local function each(f) local t = {} for i = PAD + 1, #lines - PAD do t[#t + 1] = i .. ':' .. vim.inspect(f(lines[i], i)):gsub('%s+', ' ') end return t end
local function said(command) local ok, r = pcall(api.nvim_exec2, command, { output = true }) return { ok and r.output or tostring(r):match('E%d+.*') } end
local function drawn()
  vim.cmd('redraw')
  local t = {}
  for i = PAD + 1, #lines - PAD, 50 do
    fn.winrestview({ topline = i, lnum = i, col = 0 }) vim.cmd('redraw!')
    for r = 1, 50 do
      local plain, row = fn.screenattr(r, 95), {}
      for c = 1, 24 do row[c] = fn.screenattr(r, c) == plain and '.' or 'x' end
      t[#t + 1] = (i + r - 1) .. ':' .. table.concat(row)
    end
  end
  return t
end
local function moves(key, from)
  fn.cursor(from, 1)
  return walk(function() local a = api.nvim_win_get_cursor(0) pcall(vim.cmd, 'silent! normal! ' .. key) local b = api.nvim_win_get_cursor(0) if b[1] ~= a[1] or b[2] ~= a[2] then return b[1] .. ',' .. b[2] end end)
end
local ways = {
  { 's all', function(p) return changed('%s/' .. p .. '/ZZ/g') end },
  { 's first', function(p) return changed('%s/' .. p .. '/ZZ/') end },
  { 's twice', function(p) return changed('%s/' .. p .. '/-&-/g') end },
  { 's count', function(p) return said('%s/' .. p .. '//gn') end },
  { 'g', function(p) return changed('g/' .. p .. '/call setline(".", "HIT")') end },
  { 'v', function(p) return changed('v/' .. p .. '/call setline(".", "NOT")') end },
  { 'g delete', function(p) return changed('g/' .. p .. '/d') end },
  { 'g s', function(p) return changed('g/' .. p .. '/s//Y/g') end },
  { 'searchpos', function(p) fn.cursor(1, 1) return positions(function() return fn.searchpos(p, 'W') end) end },
  { 'searchpos back', function(p) fn.cursor(#lines, 1) return positions(function() return fn.searchpos(p, 'bW') end) end },
  { 'searchpos end', function(p) fn.cursor(1, 1) return positions(function() return fn.searchpos(p, 'eW') end) end },
  { 'searchpos timeout', function(p) fn.cursor(1, 1) return positions(function() return fn.searchpos(p, 'W', 0, 9000) end) end },
  { 'n', function(p) fn.setreg('/', p) return moves('n', 1) end },
  { 'N', function(p) fn.setreg('/', p) return moves('N', #lines) end },
  { '5n', function(p) fn.setreg('/', p) return moves('5n', 1) end },
  { 'slash', function(p) fn.cursor(1, 1) return moves('/' .. p .. '\r', 1) end },
  { 'star', function(p) fn.setline(1, p .. ' x') local a = moves('*', 1) vim.cmd('silent! undo') return a end },
  { 'searchcount', function(p) return each(function(_, i) fn.cursor(i, 1) local r = fn.searchcount({ pattern = p, maxcount = 0, timeout = 0 }) return { r.current, r.total, r.exact_match } end) end },
  { 'vimgrep', function(p) pcall(vim.cmd, 'silent! vimgrep /' .. p .. '/gj text') return vim.tbl_map(function(e) return e.lnum .. ',' .. e.col .. ',' .. e.end_col end, fn.getqflist()) end },
  { 'vimgrep buffer', function(p) pcall(vim.cmd, 'silent! vimgrep /' .. p .. '/j %') return vim.tbl_map(function(e) return e.lnum .. ',' .. e.col .. ',' .. e.end_col end, fn.getqflist()) end },
  { 'match', function(p) return each(function(l) return { fn.match(l, p), fn.match(l, p, 1), fn.match(l, p, 0, 2), fn.matchend(l, p) } end) end },
  { 'matchstr', function(p) return each(function(l) return { fn.matchstr(l, p), fn.matchstrpos(l, p), fn.matchlist(l, p) } end) end },
  { 'split', function(p) return each(function(l) return { fn.split(l, p), fn.split(l, p, 1) } end) end },
  { 'substitute', function(p) return each(function(l) return { fn.substitute(l, p, 'Z', 'g'), fn.substitute(l, p, 'Z', '') } end) end },
  { '=~', function(p) vim.g.p = p return each(function(l) vim.g.l = l return api.nvim_eval('[g:l =~ g:p, g:l =~# g:p, g:l =~? g:p, g:l !~ g:p]') end) end },
  { 'match list', function(p) return { fn.match(lines, p), fn.match(lines, p, PAD + 20), table.concat(vim.tbl_map(function(m) return m.idx .. ',' .. m.byteidx .. ',' .. m.text end, fn.matchstrlist(lines, p)), ' ') } end },
  { 'matchbufline', function(p) return vim.tbl_map(function(m) return m.lnum .. ',' .. m.byteidx .. ',' .. m.text end, fn.matchbufline('%', p, 1, '$')) end },
  { 'vim.regex', function(p) local r = vim.regex(p) return each(function(l, i) return { { r:match_str(l) }, { r:match_line(0, i - 1) } } end) end },
  { 'filter', function(p) vim.g.p = p vim.g.l = lines return { vim.json.encode(api.nvim_eval('filter(copy(g:l), "v:val =~ g:p")')) } end },
  { 'sort', function(p) return changed(PAD + 1 .. ',' .. #lines - PAD .. 'sort /' .. p .. '/') end },
  { 'ilist', function(p) return said('1,$ilist! /' .. p .. '/') end },
  { 'dlist', function(p) vim.o.define = p local r = said('1,$dlist! /q/') vim.o.define = '' return r end },
  { 'filter command', function(p) return said('filter /' .. p .. '/ %print') end },
  { 'range', function(p) return said('silent! 1 | silent! /' .. p .. '/;/' .. p .. '/number') end },
  { 'hlsearch', function(p) fn.setreg('/', p) vim.o.hlsearch = true local r = drawn() vim.o.hlsearch = false return r end },
  { 'matchadd', function(p) local id = fn.matchadd('Error', p) local r = drawn() fn.matchdelete(id) return r end },
  { 'syntax match', function(p) vim.cmd('syntax clear | syntax match Error /' .. p .. '/') local r = each(function(l, i) local t = {} for c = 1, #l do t[c] = fn.synID(i, c, 1) end return t end) vim.cmd('syntax clear') return r end },
  { 'syntax keyword', function(p) if not p:match('^%w+$') then return {} end vim.cmd('syntax clear | syntax keyword Error ' .. p) local r = each(function(l, i) local t = {} for c = 1, #l do t[c] = fn.synID(i, c, 1) end return t end) vim.cmd('syntax clear') return r end },
  { 'taglist', function(p) return vim.tbl_map(function(t) return t.cmd end, fn.taglist(p)) end },
  { 'searchpair', function(p) return each(function(_, i) local r = {} for _, f in ipairs({ 'nW', 'nbW', 'ncW', 'nbcW', 'nmrW' }) do fn.cursor(i, 1) r[#r + 1] = fn.searchpairpos(p, '', 'q', f, '', i + 3) fn.cursor(i, 99) r[#r + 1] = fn.searchpairpos('q', '', p, f, '', math.max(i - 3, 1)) end return r end) end },
  { 'searchpair brackets', function() return each(function(_, i) local r = {} for _, pair in ipairs({ { '(', ')' }, { '(', '/' }, { '\\[', '(' } }) do for _, f in ipairs({ 'nW', 'nbW', 'ncW' }) do for _, c in ipairs({ 1, 99 }) do for _, skip in ipairs({ '', 'line(".") % 3 == 0' }) do
    fn.cursor(i, c) r[#r + 1] = fn.searchpairpos(pair[1], '', pair[2], f, skip, f == 'nbW' and math.max(i - 9, 1) or i + 9) end end end end return r end) end },
}
local only = vim.env.WAYS and vim.regex(vim.env.WAYS)
-- The last ones start with a mark, which belongs to the character before it (#815, #816).
local texts = { 'a', 'fa', '(', '/', 'foo)', 'ok', 'is', 'k', 'sa', 'a\u{200d}', 'a\u{301}', 'a\u{1f3fb}b', '\u{200d}', '\u{200d}a', '\u{301}a', '\u{1f3fb}' }
for _, text in ipairs(texts) do
  build(text)
  vim.cmd('silent! %bwipe! | silent edit! text | setlocal undolevels=1000')
  local tags = { '!_TAG_FILE_SORTED\t0\t//' }
  for i = PAD + 1, #lines - PAD do if lines[i] ~= '' then tags[#tags + 1] = lines[i]:gsub(' ', '_') .. '\ttext\t' .. i end end
  fn.writefile(tags, 'tags')
  for _, engine in ipairs({ 0, 1, 2 }) do for _, ic in ipairs({ false, true }) do for _, arabic in ipairs(text == 'fa' and { true, false } or { true }) do
    vim.o.regexpengine, vim.o.ignorecase, vim.o.arabicshape = engine, ic, arabic
    for _, way in ipairs(ways) do if (not only or only:match_str(way[1])) and not (text ~= '(' and way[1] == 'searchpair brackets')
      -- nvim finds "sa" with an overlong "a" there, and not "\\<sa": its check for a text that must appear, which
      -- engine 1 does before a "\\<", counts bytes, and counts less of them after some lines.
      and not (text == 'sa' and way[1] == 'star' and engine == 1 and ic) then
      local ok, row = pcall(way[2], (text:gsub('/', '\\/')))
      out[#out + 1] = vim.json.encode({ case = ('%s of "%s", re=%d%s%s'):format(way[1], text, engine, ic and ' ic' or '', arabic and '' or ' noarabicshape'), row = ok and row or { 'ERROR ' .. tostring(row) } })
    end end
  end end end
end
fn.writefile(out, vim.env.OUT)
vim.cmd('qa!')
"""
# A file of some kilobytes is in the store of large files then.
KINDS = {"small": {}, "large": {"RVIM_LARGE_FILE_THRESHOLD": "100"}}


def run(binary: str, kind: str, more: dict[str, str]) -> list[dict]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "t.lua").write_text(SCRIPT)
        out = home / "out"
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua"], cwd=home,
            env=editor_env(binary, home, OUT=str(out), PAD="1100", **KINDS[kind], **more),
            stdin=subprocess.DEVNULL, capture_output=True, text=True, errors="replace", timeout=900,
        )  # fmt: skip
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-900:]}"
        # Bytes that are no text come as they are.
        return [json.loads(line, strict=False) for line in out.read_bytes().decode("latin-1").split("\n") if line]


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    more = {"WAYS": sys.argv[2]} if len(sys.argv) > 2 else {}
    with ThreadPoolExecutor(2) as pool:
        nvim = pool.submit(run, str(oracle_path()), "small", more)
        ours = {kind: pool.submit(run, rvim, kind, more) for kind in KINDS}
        want = nvim.result()
        bad = 0
        for kind, job in ours.items():
            got = job.result()
            assert [row["case"] for row in got] == [row["case"] for row in want], (len(got), len(want))
            for mine, theirs in zip(got, want):
                a, b = mine["row"], theirs["row"]
                if a != b:
                    bad += 1
                    only_mine = [x for x in a if x not in b][:3] if isinstance(a, list) else a
                    only_theirs = [x for x in b if x not in a][:3] if isinstance(b, list) else b
                    print(f"FAIL {mine['case']} ({kind})\n   rvim {str(only_mine)[:300]}\n   nvim {str(only_theirs)[:300]}")
    assert more or len(want) > 1500, len(want)
    print(f"places of a text between odd characters: {len(want)} ways to look, {bad} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
