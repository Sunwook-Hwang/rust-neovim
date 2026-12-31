#!/usr/bin/env python3
"""Trees after edits and the matches of captures are those of nvim 0.12.6 (#770).

Text typed into a line of a file of several blocks is counted again with the next lines that are deleted: on_bytes gives a
wrong number, in nvim too. nvim reads one line at a time and is right again at the next one; rvim read 4 KB at a time and
kept a wrong tree behind the edit. Now rvim has the tree of a parse from the start after each edit (#833), and that one
is compared: nvim's own tree is wrong after 2 of them. And tree-sitter copies the state of a match with its id: iter_captures() gave the match
of the other state.

usage: treesitter_edit_match_parity.py <binary>
"""

import sys

from _same_answers import compare

SCRIPT = r"""
lua << EOF
local a, out = vim.api, {}
local function put(...) out[#out + 1] = table.concat(vim.tbl_map(tostring, { ... }), ' ') end
local function tree(root) return vim.fn.sha256(root:sexpr()):sub(1, 12) end
local seed = 1
local function random(n) seed = (seed * 48271) % 2147483647 return seed % n + 1 end

local UNITS = {
  lua = { '-- comment TODO: x', 'local a = {1, "x", [[y]]}', 'local function f(x)', '  return x + 1 -- one', 'end', '', 'local long = "' .. ('é漢 '):rep(90) .. '"', 'for i = 1, 3 do print(i) end' },
  markdown = { '# Title `code`', '', 'Some *emph* and **bold** [link](http://x.y) text', '', '```lua', 'local a = 1', '```', '', '- item one', '- item 日本 two', '', '| a | b |', '|---|---|', '| 1 | `2` |', '' },
  c = { 'int main(void) {', '  return f(1, a, "x"); /* c */', '}', '', '#define X 1', 'struct s { int a; };' },
}
local KEYS = { 'iEOF\27', 'Ax\27', 'i--[[\27', 'V2jd', 'dd', 'yyp', 'O/*\27', 'J', 'i```\27', 'x', 'o"\27', 'u', 'Vjd' }
for _, lang in ipairs({ 'lua', 'markdown', 'c' }) do
  local lines = {}
  while #lines < 500 do vim.list_extend(lines, UNITS[lang]) end
  for round = 1, 12 do
    vim.cmd('enew!')
    a.nvim_buf_set_lines(0, 0, -1, false, lines)
    local parser = vim.treesitter.get_parser(0, lang)
    parser:parse()
    local sum = 0
    a.nvim_buf_attach(0, false, { on_bytes = function(_, _, _, _, _, _, _, _, old, _, _, new) sum = sum + new - old end })
    a.nvim_win_set_cursor(0, { random(200), 0 })
    for _ = 1, 8 do
      local keys = KEYS[random(#KEYS)]
      vim.cmd('silent! normal! ' .. keys)
      parser:parse()
      local fresh = vim.treesitter.languagetree.new(a.nvim_get_current_buf(), lang)
      local whole = tree(fresh:parse()[1]:root())
      fresh:destroy()
      put(lang, round, keys:gsub('\27', '<Esc>'), sum, whole)
      if vim.rvim and whole ~= tree(parser:trees()[1]:root()) then put('another tree than that of the whole text') end
    end
  end
end

local function captures(source, query)
  local root = vim.treesitter.get_string_parser(source, 'c'):parse()[1]:root()
  local parsed = vim.treesitter.query.parse('c', query)
  for id, node, _, match in parsed:iter_captures(root, source) do
    local held = {}
    for index, nodes in pairs(match:captures()) do
      for _, one in ipairs(nodes) do held[#held + 1] = parsed.captures[index] .. '@' .. table.concat({ one:range() }, ',') end
    end
    table.sort(held)
    put(parsed.captures[id], table.concat({ node:range() }, ','), (match:info()), table.concat(held, ' '))
  end
end
local QUERIES = {
  '(call_expression arguments: (argument_list ((identifier) @x ","? @c)*)) @call',
  '(argument_list (_) @a "," @s (_) @b) @list',
  '(argument_list ((_) @a . "," @s)+ (identifier)? @last)',
  '(compound_statement (_)* @before (expression_statement) @this (_)? @after)',
  '((comment)+ @doc . (expression_statement)? @next)',
}
for _, query in ipairs(QUERIES) do
  captures('void f(void) { g(a, 1, b, c); }', query)
  captures('void f(void) { /* 1 */ /* 2 */ g(a, h(b, c, 2), "x", d); i(); /* 3 */ j(1, 2, k, l, m); }', query)
end
vim.g.o = out
EOF
"""

if __name__ == "__main__":
    sys.exit(compare(sys.argv, SCRIPT))
