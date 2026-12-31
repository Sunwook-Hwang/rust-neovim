#!/usr/bin/env python3
"""Tree-sitter reads all that is stored of a line whose end cannot be converted (++bad=drop), as in nvim (#943).

nvim keeps a NUL and the dropped bytes behind the text of the last line. The parser gets them, and so do the
predicates of a query, the language of an injection and the positions of vim.regex:match_line(). The highlighter of
rvim gave its predicates the text up to the NUL: `#lua-match? "%z"` was false and `#eq?` true where nvim has it the
other way round, on the screen only. match_line() raised "invalid end" for a position behind the text.
"""

import sys

from _same_answers import compare

SCRIPT = r"""
set columns=40 lines=8 termguicolors noswapfile laststatus=0
lua << EOF
local api, fn, ts = vim.api, vim.fn, vim.treesitter
local out = {}
local function say(...) out[#out + 1] = fn.strtrans(vim.inspect({ ... }, { newline = '', indent = '' })) end
local function open(bytes)
  local file = assert(io.open('in', 'wb'))
  file:write(bytes)
  file:close()
  vim.cmd('silent! %bwipe! | silent! edit! ++enc=utf-8 ++bad=drop in')
  return api.nvim_get_current_buf()
end
-- The highlighter parses in steps of a few milliseconds. When the machine is slow the first redraw comes before the
-- last step, in both editors: the picture is that of a redraw which had nothing to wait for.
local function redraw_parsed()
  local highlighter = ts.highlighter.active[api.nvim_get_current_buf()]
  local waited
  repeat
    vim.cmd('redraw!')
    waited = highlighter.parsing
    vim.wait(20000, function() return not highlighter.parsing end, 1)
  until not waited or highlighter.parsing
end
-- The numbers of attributes are the editor's own: the first one of the screen is 1, and so on.
local function screen()
  redraw_parsed()
  local seen, count, rows = {}, 0, {}
  for row = 1, 5 do
    local line = {}
    for col = 1, 40 do
      local attr = fn.screenattr(row, col)
      if not seen[attr] then count = count + 1; seen[attr] = count end
      line[col] = seen[attr]
    end
    rows[row] = table.concat(line)
  end
  return table.concat(rows, ' ')
end
for i, name in ipairs({ 'keyword', 'string', 'comment', 'number', 'variable' }) do
  api.nvim_set_hl(0, '@' .. name .. '.lua', { fg = i * 0x203040 })
end
api.nvim_set_hl(0, '@keyword.vim', { fg = 0xff0000, bold = true })

local tails = { '', '\n', '\195', '\240\170\181', '\226\130', '\195\n' }
local texts = { 'local a = 1\nlocal s = "ok', 'local a = 1 -- ok', '-- ok', 'x = 1\n--[[ ok\nok', 'ok = ok', 'local s = [[ok\n\nok]] ok',
  'local s = "\237\149\156" -- \237\149\156' }
local predicates = { '(#lua-match? @string "%z")', '(#not-lua-match? @string "%z")', '(#lua-match? @string "k$")', '(#lua-match? @string "^.*k.?.?.?.?$")',
  '(#eq? @string "ok")', '(#not-eq? @string "ok")', '(#eq? @string "-- ok")', '(#any-of? @string "ok" "-- ok" " ok")', '(#contains? @string "k")',
  '(#not-contains? @string "ok")', '(#match? @string "k$")', '(#vim-match? @string "ok$")', '(#any-eq? @string "ok")', '(#any-lua-match? @string "%z")' }
for _, text in ipairs(texts) do
  for _, tail in ipairs(tails) do
    local buf = open(text .. tail)
    local tree = ts.get_parser(buf, 'lua'):parse()[1]
    say(text, tail, fn.line2byte(fn.line('$') + 1), { tree:root():range(true) })
    for _, predicate in ipairs(predicates) do
      local query = ([[((chunk) @string %s) ((ERROR) @string %s) ((identifier) @string %s) ((comment) @string %s) ((comment_content) @string %s)
        ((string) @string %s)]]):gsub('%%s', function() return predicate end)
      ts.query.set('lua', 'highlights', query)
      ts.start(buf, 'lua')
      local found = {}
      for _, node in ts.query.get('lua', 'highlights'):iter_captures(tree:root(), buf) do
        found[#found + 1] = { node:type(), ts.get_node_text(node, buf) }
      end
      say(predicate, screen(), found)
      ts.stop(buf)
    end
    ts.query.set('lua', 'highlights', '((identifier) @string (#eq? @string @string)) ((chunk (_) @keyword (comment) @comment) (#not-eq? @keyword @comment))')
    ts.start(buf, 'lua')
    say('two nodes', screen())
    ts.stop(buf)
  end
end

-- The language of an injection is the text of a node.
ts.query.set('lua', 'highlights', '(identifier) @variable')
ts.query.set('lua', 'injections', [[(chunk (function_call (arguments (string content: (string_content) @injection.content)))
  (comment content: (comment_content) @injection.language))]])
for _, tail in ipairs(tails) do
  for _, language in ipairs({ 'vim', 'lua', 'none' }) do
    local buf = open('f("let x = 1") --' .. language .. tail)
    ts.start(buf, 'lua')
    local shown = screen()
    ts.get_parser(buf):parse(true)
    local names = vim.tbl_keys(ts.get_parser(buf):children())
    table.sort(names)
    say('injection', tail, language, names, shown)
    ts.stop(buf)
  end
end

for _, text in ipairs({ '', 'ok', 'a ok b', '\237\149\156k' }) do
  for _, tail in ipairs(tails) do
    local buf = open('first\n' .. text .. tail)
    for _, pattern in ipairs({ 'k', 'k$', '^', '$', '.*', [[\%x00]], [[[^ -~]\+]], 'zz' }) do
      local regex = vim.regex(pattern)
      for from = 0, #text + 5 do
        local row = { pcall(regex.match_line, regex, buf, fn.line('$') - 1, from) }
        for to = 0, #text + 5 do
          vim.list_extend(row, { '/', pcall(regex.match_line, regex, buf, fn.line('$') - 1, from, to) })
        end
        say(text, tail, pattern, from, row)
      end
    end
  end
end
vim.g.o = out
EOF
"""

if __name__ == "__main__":
    sys.exit(compare(sys.argv, SCRIPT))
