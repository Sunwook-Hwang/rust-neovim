#!/usr/bin/env python3
# mode: positional-binary (binary under test is argv[1])
"""Random highlight and injection queries draw and inject what they do in nvim 0.12.6 (#915 #918 #920).

rvim matches the queries of the highlighter and of the injections in Rust. Each run makes a text and
queries from the node types of its tree, with captures that several patterns share, predicates and
directives (`set!`, `offset!`, `trim!`, `gsub!`, priorities, languages from captures, from file names, of
the parent, combined ones), also odd ones that nvim refuses. The cells of the screen, the regions of the
injected languages and the errors have to be those of nvim, also after edits.

usage: treesitter_random_query_parity.py <binary> [first seed] [seeds]
"""

import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

STEPS = 5

SCRIPT = r"""
-- The order of names in `pairs()` is another one in each process, and with it the order of the trees of the
-- injected languages: here it is that of the names.
do
  local next = next
  local old = pairs
  function pairs(t)
    if type(t) ~= 'table' or getmetatable(t) ~= nil then return old(t) end
    local keys, names = {}, {}
    for k in next, t do
      if type(k) == 'string' then names[#names + 1] = k else keys[#keys + 1] = k end
    end
    if #names < 2 then return old(t) end
    table.sort(names)
    vim.list_extend(keys, names)
    local i = 0
    return function()
      repeat i = i + 1 until keys[i] == nil or t[keys[i]] ~= nil
      if keys[i] ~= nil then return keys[i], t[keys[i]] end
    end, t, nil
  end
end
local api = vim.api
local seed = tonumber(vim.env.SEED)
local state = seed * 7919 + 17
local function rnd(n)
  state = (state * 1103515245 + 12345) % 2147483648
  return math.floor(state / 65536) % n + 1
end
local function pick(t) return t[rnd(#t)] end
local function chance(percent) return rnd(100) <= percent end
local out = {}
local function P(...)
  local t = {}
  for i = 1, select('#', ...) do
    local v = select(i, ...)
    t[i] = type(v) == 'string' and v or vim.inspect(v, { newline = ' ', indent = '' })
  end
  out[#out + 1] = (table.concat(t, ' '):gsub('0x%x+', '0x'):gsub('[^%s\']*%.lua:%d+: ', ''):gsub('vim/[%w_/]+:%d+: ', ''))
end
vim.o.columns, vim.o.lines, vim.o.swapfile, vim.o.termguicolors = 60, 24, false, true
-- A function of the user in the place of nvim's, as from init.lua: vim.treesitter is not loaded yet.
local extmarks = 0
if seed % 7 == 0 then
  assert(package.loaded['vim.treesitter.highlighter'] == nil)
  local old = api.nvim_buf_set_extmark
  api.nvim_buf_set_extmark = function(...) extmarks = extmarks + 1 return old(...) end
end
vim.g._ts_force_sync_parsing = true
vim.o.laststatus, vim.o.ruler, vim.o.showcmd = 0, false, false

local ts = vim.treesitter
local TEXTS = {
  lua = {
    'local x = "abc" -- comment', 'vim.cmd("set nu")', 'print([[', 'long text', ']])', 'local function f(a, b)', '  return a + b, "x.lua"',
    'end', 'if x == 10 then y = nil end', 'local t = { a = 1, "lua", c = f(2) }', '-- TODO: é 😀 word', '', '  s = "vim"', "q = 'c'", 'return t.a.b.c',
  },
  c = {
    '#include <stdio.h>', 'int main(void) {', '  char *s = "abc\\n";', '  return x + 1; // comment', '}', '/* long', ' text é */', 'struct a { int b; };',
    '#define X(a) \\', '  a + 1', '', 'static int y = 10;', '  if (x == 1) y("lua");', "char c = 'c';",
  },
  query = {
    '(identifier) @variable', '; comment', '((string) @a (#eq? @a "x"))', '[', ' "local" "end"', '] @keyword', '', '(call name: (identifier) @f)',
  },
  markdown = { '# Title', '', '```lua', 'local x = 1', '```', '- item `code`', '  more *text*', '> quote', '', '| a | b |', '|---|---|', '| 1 | 2 |', '```c', 'int x;' },
}
local lang = pick({ 'lua', 'lua', 'lua', 'c', 'c', 'query', 'markdown' })
local function line() return pick(TEXTS[lang]) end
local lines = {}
for i = 1, 4 + rnd(22) do lines[i] = line() end
local buf = api.nvim_create_buf(true, false)
api.nvim_set_current_buf(buf)
api.nvim_buf_set_lines(buf, 0, -1, false, lines)

-- the named nodes of the text, each with its named children
local nodes, texts, anonymous = {}, {}, {}
do
  local seen = {}
  local function walk(node)
    if node:named() and not node:missing() and node:type() ~= 'ERROR' then
      local kids = {}
      for child, field in node:iter_children() do
        if child:named() and not child:missing() and child:type() ~= 'ERROR' then
          kids[#kids + 1] = (field and field .. ': ' or '') .. '(' .. child:type() .. ')'
        elseif not child:named() and child:type():match('^%l+$') and not seen[child:type()] then
          seen[child:type()] = true
          anonymous[#anonymous + 1] = child:type()
        end
      end
      nodes[#nodes + 1] = { type = node:type(), kids = kids }
      local text = ts.get_node_text(node, buf)
      if #text < 20 and not text:find('[\n"\\]') then texts[#texts + 1] = text end
    end
    for child in node:iter_children() do walk(child) end
  end
  walk(ts.get_string_parser(table.concat(lines, '\n') .. '\n', lang):parse()[1]:root())
  if #texts == 0 then texts[1] = 'x' end
end

local function quoted(text) return '"' .. text:gsub('\\', '\\\\'):gsub('"', '\\"') .. '"' end
local function some_text()
  local text = pick(texts)
  return quoted(chance(30) and text:sub(1, rnd(3)) or text)
end
local function some_type() return quoted(pick(nodes).type) end
local function predicate(captures)
  local name = pick({ 'eq?', 'any-of?', 'contains?', 'lua-match?', 'has-ancestor?', 'has-parent?', 'eq?', chance(20) and 'match?' or 'eq?' })
  if chance(25) and not name:find('has') and name ~= 'any-of?' then name = 'any-' .. name end
  if chance(30) then name = 'not-' .. name end
  local args
  if name:find('has') then
    args = some_type() .. (chance(40) and ' ' .. some_type() or '')
  elseif name:find('lua%-match') then
    args = quoted(pick({ '^%l+$', '%d', '[%a_]+$', '^.$', 'a.-c', '%s', '^%-%-', '()x', '%f[%w]%l', '[^%w]' }))
  elseif name:find('match') then
    args = quoted(pick({ '^\\l\\+$', '\\d', 'c$' }))
  elseif name:find('eq') and chance(30) then
    args = '@' .. pick(captures)
  else
    args = some_text()
    if not name:find('eq') then while chance(50) do args = args .. ' ' .. some_text() end end
  end
  return ('(#%s @%s %s)'):format(name, pick(captures), args)
end
-- a pattern with a few captures, and what `more` puts behind them
local function pattern(names, more)
  local node = pick(nodes)
  local captures = {}
  local function capture() local name = pick(names) captures[#captures + 1] = name return ' @' .. name end
  local text
  if #anonymous > 0 and chance(8) then
    text = quoted(pick(anonymous)) .. capture()
  elseif #node.kids > 0 and chance(55) then
    local at = rnd(#node.kids)
    text = '(' .. node.type .. ' ' .. node.kids[at] .. pick({ '', '', '*', '+', '?' }) .. capture()
    if node.kids[at + 1] and chance(40) then text = text .. ' ' .. node.kids[at + 1] .. (chance(70) and capture() or '') end
    text = text .. ')' .. (chance(60) and capture() or '')
  else
    text = (chance(10) and '(_)' or '(' .. node.type .. ')') .. capture() .. (chance(15) and capture() or '')
  end
  while chance(30) do text = text .. ' ' .. predicate(captures) end
  return '(' .. text .. more(captures) .. ')'
end
local PRIORITIES = { '90', '101', '105', '150', '100', '200', '4096', '0' }
local function highlight(captures)
  local text = ''
  if chance(25) then text = text .. ('(#set! priority %s)'):format(pick(PRIORITIES)) end
  if chance(20) then text = text .. ('(#set! @%s priority %s)'):format(pick(captures), pick(PRIORITIES)) end
  if chance(4) then text = text .. '(#set! conceal "-")' end
  if chance(4) then text = text .. ('(#offset! @%s 0 1 0 -1)'):format(pick(captures)) end
  if chance(2) then text = text .. ('(#set! priority %s)'):format(pick({ '65535', '65536', '-1', '1.5', 'x' })) end
  return text
end
-- Not the language of the text itself: a node that is injected as it is has a node again that is.
local LANGS = vim.tbl_filter(function(name) return vim.trim(name):lower() ~= lang end, { 'vim', 'lua', 'c', 'query', 'C', 'no-such', ' lua ', 'vimdoc' })
local function injection(captures)
  local text = ('(#not-any-of? @%s "lua" "x.lua" "c")'):format(pick(captures))
  if chance(55) then text = text .. ('(#set! injection.language %s)'):format(quoted(pick(LANGS))) end
  if chance(3) then text = text .. '(#set! injection.parent)' end
  if chance(25) then text = text .. '(#set! injection.combined)' end
  if chance(35) then text = text .. '(#set! injection.include-children)' end
  if chance(20) then
    local rows = chance(15) and { '-1', '1', '1', '0' } or { '0', '0', '0', '0' }
    text = text .. ('(#offset! @%s %s %s %s %s)'):format(pick(captures), pick(rows), pick({ '0', '1', '2', '-1' }), pick(rows), pick({ '0', '-1', '-2', '1' }))
  end
  if chance(3) then text = text .. ('(#trim! @%s 1 1 1 1)'):format(pick(captures)) end
  if chance(3) then text = text .. ('(#gsub! @%s "a" "b")'):format(pick(captures)) end
  return text
end
local function patterns(n, names, more)
  local list = {}
  while #list < n do
    local text = pattern(names, more)
    if pcall(ts.query.parse, lang, text) then list[#list + 1] = text end
  end
  return table.concat(list, '\n')
end

local GROUPS = { 'a', 'b', 'c', 'd.e', 'spell', 'nospell', '_x' }
for i, name in ipairs({ 'a', 'b', 'c', 'd', 'd.e' }) do
  api.nvim_set_hl(0, '@' .. name, { fg = i, bg = i % 2 == 0 and i * 256 or nil, bold = i == 3, italic = i == 4 })
end
local highlights = patterns(2 + rnd(10), GROUPS, highlight)
local injections = patterns(rnd(5), { 'injection.content', 'injection.content', 'injection.content', 'injection.language', 'injection.filename', '_y' }, injection)
P(lang, highlights)
P(injections)
ts.query.set(lang, 'highlights', highlights)
-- The injected languages inject nothing, or `lang` in them would do so again without end.
for _, name in ipairs({ 'c', 'lua', 'query', 'vim', 'vimdoc', 'markdown', 'markdown_inline' }) do
  ts.query.set(name, 'injections', name == lang and injections or '')
end

local function regions(parser, depth)
  local langs = {}
  for name, child in vim.spairs(parser:children()) do
    langs[#langs + 1] = { name, child:included_regions(), depth < 3 and regions(child, depth + 1) or nil }
  end
  return langs
end
local function look()
  local ok, err = pcall(vim.cmd, 'redraw!')
  if not ok then P('redraw', err) end
  local rows = {}
  for row = 0, 21 do
    local cells = {}
    for col = 0, 59 do cells[#cells + 1] = api.nvim__inspect_cell(1, row, col)[2] end
    local parts, from = {}, 1
    for i = 2, 61 do
      if not vim.deep_equal(cells[i], cells[from]) then
        parts[#parts + 1] = from .. vim.inspect(cells[from], { newline = '', indent = '' })
        from = i
      end
    end
    rows[#rows + 1] = table.concat(parts, ' ')
  end
  P(table.concat(rows, '\n'))
end
local parser = ts.get_parser(buf, lang)
local function parse()
  local ok, err = pcall(function()
    parser:parse(true)
    return regions(parser, 1)
  end)
  P('parse', err)
end
vim.wo.spell = chance(30)
parse()
local ok, err = pcall(ts.start, buf, lang)
if not ok then P('start', err) end
look()
for _ = 1, tonumber(vim.env.STEPS) do
  local count = api.nvim_buf_line_count(buf)
  local row = rnd(count) - 1
  local what = rnd(5)
  if what == 1 then
    api.nvim_buf_set_lines(buf, row, row, false, { line(), line() })
  elseif what == 2 and count > 3 then
    api.nvim_buf_set_lines(buf, row, row + 1, false, {})
  elseif what == 3 then
    vim.fn.winrestview({ topline = row + 1 })
  else
    local text = api.nvim_buf_get_lines(buf, row, row + 1, true)[1]
    local col = rnd(#text + 1) - 1
    api.nvim_buf_set_text(buf, row, col, row, col, { pick({ 'x', '"', ' ', '(', '1', '\\' }) })
  end
  if chance(50) then parse() end
  look()
end
P(extmarks, vim.v.errmsg, (api.nvim_exec2('messages', { output = true }).output))
io.stdout:write(table.concat(out, '\n') .. '\n')
"""


def run(binary, script, seed):
    with tempfile.TemporaryDirectory(prefix="ts-random-") as home:
        env = editor_env(binary, home, SEED=str(seed), STEPS=str(STEPS))
        done = subprocess.run(
            [binary, "--clean", "--headless", "-n", "-i", "NONE", "-c", f"luafile {script}", "-c", "qa!"],
            env=env, cwd=home, capture_output=True, text=True, errors="replace", timeout=60, stdin=subprocess.DEVNULL,
        )
    end = "" if done.returncode == 0 else f"exit {done.returncode}"
    return (done.stdout + end).splitlines()


def main():
    binary, nvim = str(Path(sys.argv[1]).resolve()), str(pinned_nvim())
    first = int(sys.argv[2]) if len(sys.argv) > 2 else 1
    count = int(sys.argv[3]) if len(sys.argv) > 3 else 60
    wrong = 0
    with tempfile.TemporaryDirectory(prefix="ts-random-") as folder, ThreadPoolExecutor(3) as pool:
        script = Path(folder) / "run.lua"
        script.write_text(SCRIPT)
        seeds = range(first, first + count)
        wanted = pool.map(lambda seed: run(nvim, script, seed), seeds)
        got = pool.map(lambda seed: run(binary, script, seed), seeds)
        for seed, want, have in zip(seeds, wanted, got):
            if want == have and len(want) > 20:
                continue
            wrong += 1
            at = next((i for i, (a, b) in enumerate(zip(want, have)) if a != b), min(len(want), len(have)))
            print("seed", seed, "line", at, "of", len(want))
            for name, lines in (("nvim", want), ("rvim", have)):
                print("  ", name, (lines[at] if at < len(lines) else "<nothing>")[:900])
    if wrong:
        sys.exit(f"FAIL: {wrong} of {count} runs differ from nvim")
    print(f"PASS: {count} runs of {STEPS} edits equal nvim")


if __name__ == "__main__":
    main()
