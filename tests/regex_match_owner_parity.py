#!/usr/bin/env python3
"""A match and its compiled pattern, as nvim 0.12.6, where one search runs inside another.

Rows: searches that start past the end of the text; patterns that compile or match again from a
`\\=` expression, an autocommand, a sort or a callback; 'regexpengine' changed in between; patterns
of which the first engine gives up; objects that own a pattern and are freed while it is in use;
`:filter`, `:sort`, matches, syntax and quickfix patterns, which all keep their program.

Usage: regex_match_owner_parity.py [rvi-binary]
"""

from __future__ import annotations

import sys
from pathlib import Path

import command_file_options_parity as harness
from _editor_env import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
CASES = r"""
local out = assert(io.open('results', 'w'))
vim.o.swapfile = false
local long = ('ab '):rep(700) .. 'end'
local lines = { 'one two one', '', 'three  ', 'foo(bar) foo', 'x', 'ünï cödé ünï', long }
local function reset()
  vim.cmd('silent! only')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.api.nvim_win_set_cursor(0, { 1, 0 })
  vim.o.regexpengine = 0
  vim.o.ignorecase = false
  vim.fn.setreg('/', 'one')
  vim.v.errmsg = ''
  vim.g.log = {}
end
local function note(name, ...)
  local text = vim.inspect({ ... }):gsub('0x%x+', '0x')
  out:write(vim.json.encode({ name, text, vim.v.errmsg, vim.api.nvim_buf_get_lines(0, 0, -1, false),
    vim.fn.getcurpos(), vim.fn.getreg('/'), vim.g.log }), '\n')
end
local function eval(text)
  reset()
  local ok, value = pcall(vim.api.nvim_eval, text)
  note('eval ' .. text, ok, value)
end
local function run(...)
  reset()
  local ok, value
  for _, line in ipairs({ ... }) do
    ok, value = pcall(vim.api.nvim_exec2, line, { output = true })
  end
  note('run ' .. table.concat({ ... }, '\n'), ok, value)
end

-- Searches from the end of the text and from behind it.
local patterns = { 'b', '$', '^', '', '\\zs', 'c\\@<=$', 'x*', '\\n', '\\%$', '\\(\\w\\@<!\\)\\@=', '\\%#=1b', '\\%#=2$', '\\%3c', '\\%>2c', '.\\{-}$', '\\_s*' }
for _, pattern in ipairs(patterns) do
  local p = vim.fn.string(pattern)
  for _, start in ipairs({ -2, 0, 2, 3, 4, 99 }) do
    for _, name in ipairs({ 'match', 'matchend', 'matchstr', 'matchlist', 'matchstrpos' }) do
      eval(("%s('abc', %s, %d)"):format(name, p, start))
      eval(("%s('abc', %s, %d, 2)"):format(name, p, start))
      eval(("%s(['abc', 'b', ''], %s, %d)"):format(name, p, start))
    end
  end
  for _, flags in ipairs({ '', 'g' }) do
    for _, sub in ipairs({ "'-'", "'\\=submatch(0) . len(submatch(0))'", "'<&>'", "'\\n'", "{m -> '[' . m[0] . ']'}" }) do
      eval(("substitute('abc abc', %s, %s, '%s')"):format(p, sub, flags))
      eval(("substitute('', %s, %s, '%s')"):format(p, sub, flags))
      eval(("substitute(\"a\\nb\", %s, %s, '%s')"):format(p, sub, flags))
    end
  end
  eval(("split('abcbd', %s)"):format(p))
  eval(("split('abcbd', %s, 1)"):format(p))
  eval(("matchstrlist(['abcb', '', 'b'], %s, {'submatches': 1})"):format(p))
  eval(("matchbufline('%%', %s, 1, 6)"):format(p))
  -- The cursor or the start of the search is past the end of its line.
  for _, col in ipairs({ 1, 11, 12, 13, 2147483647 }) do
    for _, flags in ipairs({ '', 'c', 'n', 'b', 'bc', 'z', 'cz', 'e', 'ce', 'W', 'cW', 'w' }) do
      eval(('[cursor(1, %d), searchpos(%s, "%s"), getcurpos()]'):format(col, p, flags))
    end
  end
  for _, flags in ipairs({ '', 'c', 'cz', 'bc', 'e' }) do
    reset()
    vim.o.virtualedit = 'all'
    vim.fn.cursor(1, 11, 30)
    note('virtual ' .. pattern .. flags, pcall(vim.fn.searchpos, pattern, flags))
    vim.o.virtualedit = ''
  end
end

-- Searches that are typed, with their offsets, chains and the pattern before them, and those with limits.
for _, engine in ipairs({ 0, 1, 2 }) do
  for _, keys in ipairs({ '*', '#', 'g*', '3*', 'n', 'N', '/one\r', '?one\r', '//\r', '//e\r', '/one/e+1\rn', '/one/;/foo/b\rN', '?o?+1\r2n',
    '/zzz\r', '/[\r', '/\\n\r', '/$\rn', '/one\r//\r??\r', 'd/two\r', 'd//e\r', 'cgnxx\27n', 'vgny', '/\\%#=1on*\rnn', '/abab\rNN', 'y?one\r' }) do
    reset()
    vim.o.regexpengine = engine
    vim.fn.setreg('/', 'two')
    vim.fn.cursor(1, 5)
    note('typed ' .. keys, pcall(vim.cmd, 'normal! ' .. keys), vim.fn.getcurpos(), vim.fn.getreg('/'))
    run('let @/ = "one"', 'normal! ' .. keys)
  end
end
vim.o.regexpengine = 0
for _, args in ipairs({ "'', 0, 0", "'', 2, 1000", "'', 4, 1000", "'b', 1, 1000", "'w', 0, 1000", "'', 0, 1000, 'line(\".\") < 4'", "'n', 6, 1000, {-> Again('o') == ''}" }) do
  for _, pattern in ipairs({ 'one', 'foo', 'x$', '\\n', 'zzz', '[' }) do
    eval(("[cursor(1, 2), searchpos('%s', %s), search('%s', %s), getcurpos()]"):format(pattern, args, pattern, args))
  end
end
for _, args in ipairs({ "'(', '', ')', 'W'", "'(', '', ')', 'bW'", "'one', 'two', 'foo', 'm', '', 0, 1000", "'o', '', 'x', 'r', 'Again(\"o\") == \"\"', 5, 1000", "'[', '', ']'" }) do
  eval(("[cursor(4, 5), searchpairpos(%s), getcurpos()]"):format(args))
end
for _, line in ipairs({ '/foo/', '?one?', '/one/;/foo/p', '1;/foo/d', '/two/,/foo/j', '\\/', '\\?', '/zzz/', '/one/+1s//X/' }) do run('let @/ = "o"', line) end

-- An expression that changes the line, so that the search goes on behind its end.
vim.cmd([[
function! Shorten(...) abort
  call add(g:log, submatch(0))
  call setline('.', 'o')
  return get(a:, 1, 'N')
endfunction
function! Again(pattern) abort
  let l:in = substitute('one two one', a:pattern, '\=toupper(submatch(0))', 'g')
  return '<' . l:in . match('xxone', a:pattern) . submatch(0) . '>'
endfunction
function! Engine(n) abort
  let &regexpengine = a:n
  return substitute('one two', 'one', '\=submatch(0) . &re', 'g')
endfunction
function! Deep(n) abort
  return a:n == 0 ? '.' : substitute('one', 'one', '\=Deep(' . (a:n - 1) . ') . submatch(0)', '')
endfunction
]])
for _, sub in ipairs({ 'Shorten()', 'Shorten("")', 'Again("one")', 'Again("o\\zs.")', 'Again("two")', 'Again("[")', 'Engine(1)', 'Engine(2)', 'Deep(3)',
  'match("one", "one") . submatch(0)', 'matchstr("a one", @/)', 'execute("s/x/y/e")', 'execute("/three/")', 'search("three", "n")',
  'len(split(submatch(0), "o"))', 'searchcount().total', 'setreg("/", "two") . submatch(0)',
  'setreg("/", "") . execute("syntax match Z /o./ | redraw | syntax clear | redraw") . submatch(0)', 'execute("runtime! syntax/c.vim") . synID(1, 1, 1) . submatch(0)',
  'execute("let g:id = matchadd(\\"Todo\\", \\"o.\\") | redraw | call matchdelete(g:id) | redraw") . submatch(0)' }) do
  for _, flags in ipairs({ '', 'g', 'gn', 'ge', 'gi' }) do
    run('s/one/\\=' .. sub .. '/' .. flags)
    run('%s/\\<o\\w*\\|foo/\\=' .. sub .. '/' .. flags)
  end
  eval("substitute('one two one', 'one', '\\=" .. sub:gsub("'", "''") .. "', 'g')")
  eval("substitute('one two one', '\\%#=1one', '\\=" .. sub:gsub("'", "''") .. "', 'g')")
end
for _, line in ipairs({ 's/\\n/ /', 's/$/!/g', 's/o\\n\\_.*x/X/', '%s/^/>/g', '%s/$/\\r/', 'g/one/s/$/,/', 'v/o/d', 'g/o/g/n/d',
  'g/foo/s//bar/g', 'g/\\%#=1o\\+/normal! Ax', 'g/one/let &re = 1', 'g/o/call Again("o")', 's/\\%#=1one\\|two/x/g', '%s/\\v(o)(n)@=/\\2\\1/g',
  'sort /o/', 'sort /o/ r', 'sort! n /\\%#=1o/', 'sort /[/', 'sort /\\w\\@<!/ r', 'uniq /o/', '%j | s/\\s\\+/_/g' }) do
  run(line)
end

-- An autocommand or a callback that matches while a command with a pattern runs.
for _, event in ipairs({ 'CursorMoved', 'TextChanged', 'BufReadPost', 'FileType', 'OptionSet' }) do
  reset()
  vim.cmd('autocmd ' .. event .. ' * call add(g:log, Again("one"))')
end
run('doautocmd CursorMoved', 'let &re = 1', 'g/one/doautocmd TextChanged')
run('edit one.txt', 'setfiletype one', 'bdelete!')
vim.cmd('autocmd! CursorMoved,TextChanged,BufReadPost,FileType,OptionSet')
eval("map(['one', 'two'], {_, v -> substitute(v, 'o', {m -> substitute('o', 'o', 'x' . m[0], '')}, 'g')})")
eval("sort(['b1', 'a2', 'c0'], {a, b -> matchstr(a, '\\d') - matchstr(b, '\\d')})")
eval("filter(['one', 'two', 'on'], 'v:val =~ \"on\" && \"one\" =~ v:val')")
eval("'one' =~ 'O' . '\\c' && 'one' !~# 'O' && 'ONE' =~? 'one'")
eval("'one' =~ '['")
eval("substitute('one', 'o', {m -> execute('let &re = 1') . m[0]}, 'g') . 'one' =~ 'one'")

-- `:filter` keeps its match in the modifiers of the command that runs.
for _, line in ipairs({ 'filter /one/ echo 1', 'filter /zlo/ let', 'filter! /o/ let g:', 'filter /[/ let g:', 'filter /l/ filter /g/ let g:',
  'filter /l/ call Again("l")', 'filter /l/ let g: | let g:', 'filter /one/ g/o/p', 'filter! /one/ g/o/p', 'filter /a/ function /^S/',
  'function /^\\(Sh\\|De\\)/', 'function /[/', 'filter /x/ exe "filter /l/ let g:"' }) do
  run('let g:zlog = 1', line)
end
reset()
note('api filter', pcall(vim.api.nvim_cmd, { cmd = 'let', args = { 'g:' }, mods = { filter = { pattern = 'zlo' } } }, { output = true }))
note('api filter', pcall(vim.api.nvim_cmd, { cmd = 'let', args = { 'g:' }, mods = { filter = { pattern = '[' } } }, { output = true }))
note('api filter', pcall(vim.api.nvim_cmd, { cmd = 'let', args = { 'g:' }, mods = { filter = { pattern = 'zlo', force = true } } }, { output = true }))
note('api parse', pcall(vim.api.nvim_parse_cmd, 'filter /zlo/ let g:', {}))

-- Regex objects of Lua: they own their program, which another engine can replace.
for _, pattern in ipairs({ 'b', '$', 'o\\zsn', '\\%#=1a*', '\\(a\\)\\@<!b', '\\w\\@<!', '[', '' }) do
  reset()
  local ok, object = pcall(vim.regex, pattern)
  note('regex ' .. pattern, ok, ok or object)
  if ok then
    for _, text in ipairs({ '', 'abc', 'a\0b', long }) do note('match_str', object:match_str(text)) end
    for _, range in ipairs({ { 0 }, { 0, 4 }, { 0, 4, 4 }, { 0, 11 }, { 0, 12 }, { 0, 2, 99 }, { 0, 5, 2 }, { 1 }, { 1, 0, 0 }, { 6, 3, 9 }, { 6, 2000 }, { 99 }, { 0, 4, -1 } }) do
      note('match_line ' .. vim.inspect(range), pcall(object.match_line, object, 0, unpack(range)))
    end
  end
  object = nil
  collectgarbage()
end

-- Matches, syntax and the search highlight, drawn again after their pattern changed.
local function drawn()
  vim.cmd('redraw')
  local row = {}
  for column = 1, 12 do row[column] = { vim.fn.screenattr(1, column), vim.fn.synIDattr(vim.fn.synID(1, column, 1), 'name') } end
  return row
end
for _, engine in ipairs({ 0, 1, 2 }) do
  reset()
  vim.o.regexpengine = engine
  vim.o.hlsearch = true
  note('drawn', drawn())
  local id = vim.fn.matchadd('Error', 'o\\w')
  vim.fn.matchadd('Todo', '\\(two\\|x\\)\\n\\_.\\{-}three', -1)
  note('drawn', drawn(), vim.fn.getmatches())
  vim.cmd('syntax clear | syntax match One /\\<one\\>/ | syntax region Two start=/t\\zsw/ end=/\\ze n\\|$/ contains=One | syntax sync linecont /\\\\$/ minlines=3')
  note('drawn', drawn())
  vim.o.regexpengine = 2 - engine
  vim.cmd('let @/ = "[" | redraw! | let @/ = "e o" | syntax match Three /e t/ containedin=ALL')
  note('drawn', drawn(), pcall(vim.fn.matchdelete, id))
  vim.cmd('ownsyntax two')
  vim.cmd('syntax match Four /one/')
  vim.cmd('split | redraw')
  vim.cmd('ownsyntax three')
  vim.cmd('syntax spell toplevel | redraw | close')
  note('drawn', drawn(), vim.fn.clearmatches())
  vim.cmd('syntax clear | nohlsearch')
  note('drawn', drawn())
end

-- Quickfix formats, tags, spell and completion patterns.
for _, format in ipairs({ '%f:%l:%m', '%Eerr %m,%C%m,%Zend', '%f|%l col %c|%m', '%D%f>,%f:%l:%m', '%-G%.%#,%m', '%f:%l:%m%r', '%[', '%+Gx%m', '%O(%f)%r,%m' }) do
  reset()
  note('efm ' .. format, pcall(vim.fn.getqflist, { efm = format, lines = { 'a.c:3:text', '', 'err one', 'more', 'end', 'b|4 col 2|t', '(q)a.c:9:rest', 'x' .. long } }))
end
vim.fn.writefile({ '!_TAG_FILE_SORTED\t1\t//', 'Alpha\tone.c\t1', 'alpha\tone.c\t2', 'beta\tone.c\t/^b/' }, 'tags')
for _, name in ipairs({ 'alpha', '^al', 'a$', '\\cALPHA', '[', '\\%#=1a', '\\w\\@<!b', '^b', '^B', '^\\cB', '^\\C[Bb]e', '^\\(al\\|be\\)', '^\\Zb', '^$', '^\\zsal', '^k', '^\\%u212a', '^\n' }) do
 for _, ignorecase in ipairs({ false, true }) do
  vim.o.ignorecase = ignorecase
  eval(("taglist(%s)"):format(vim.fn.string(name)))
  eval(("getcompletion(%s, 'tag')"):format(vim.fn.string(name)))
  eval(("getcompletion(%s, 'command')"):format(vim.fn.string(name)))
  eval(("getcompletion(%s, 'buffer')"):format(vim.fn.string(name)))
  eval(("getcompletion(%s, 'option')"):format(vim.fn.string(name)))
  eval(("bufname(%s)"):format(vim.fn.string(name)))
 end
end
vim.o.ignorecase = false
for _, line in ipairs({ 'vimgrep /one/gj %', 'vimgrep /$/gj %', 'vimgrep /\\n/j %', 'vimgrep //gj %', 'vimgrep /[/ %', 'vimgrep /\\%#=1o*/gj %' }) do
  reset()
  vim.cmd('silent write! grep.txt')
  local ok, message = pcall(vim.cmd, line)
  note(line, ok, message, vim.tbl_map(function(e) return { e.lnum, e.col, e.end_lnum, e.end_col, #e.text } end, vim.fn.getqflist()))
end
run('try | throw "one" | catch /^o\\zsn/ | let g:log = [v:exception] | endtry')
run('try | throw "one" | catch /[/ | let g:log = [1] | catch | let g:log = [v:exception] | endtry')
run('setlocal spell spellcapcheck=[.] | normal! ]s', 'setlocal spellcapcheck=[ | normal! ]s', 'setlocal nospell')
run('setlocal formatoptions+=n formatlistpat=^\\\\s*x\\\\s* breakindent breakindentopt=list:-1 linebreak', 'normal! Gox one two three\27gqip', 'redraw')
run('call setline(1, "\\\\begin") | call searchpair("begin", "", "end", "W", "Again(\\"b\\") == \\"\\"")')
run('let g:n = getscriptinfo({"name": "nosuch\\\\zs"})')
out:close()
"""


def main() -> None:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    harness.CASES = CASES
    want, got = harness.run(Path(pinned_nvim())), harness.run(rvi)
    assert len(want) == len(got) > 3400, (len(want), len(got))
    bad = [(w, g) for g, w in zip(got, want) if g != w]
    for theirs, mine in bad[:12]:
        for what, a, b in zip(("value", "errmsg", "lines", "cursor", "@/", "log"), mine[1:], theirs[1:]):
            if a != b:
                print(f"{theirs[0]}: {what}\n  rvim {str(a)[:300]}\n  nvim {str(b)[:300]}")
    if bad:
        raise SystemExit(f"FAIL: {len(bad)} of {len(want)} cases differ from nvim")
    print(f"PASS: {len(want)} cases equal nvim")


if __name__ == "__main__":
    main()
