#!/usr/bin/env python3
"""What a search for tags finds, in which order, and what each user of the matches shows of them.

The lines have every shape a tags file can have: repeats in one file and in two, static tags and tags of
the current file, other cases, fields in every order, commands with and without fields, bytes 1 and 2,
CR at the end. taglist(), the match lists of :tselect and :ltag, :tnext after an autocommand searched for
another tag, completion, :help subjects and a tagfunc run on the editor under test and on Neovim 0.12.6.
"""
import json
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parent.parent
from _editor_env import editor_env, oracle_path  # noqa: E402

PROBE = r"""
local f = vim.fn
local out = {}
local function add(...) out[#out + 1] = { ... } end
local function complete(...) return { pcall(f.getcompletion, ...) } end
local function try(cmd)
  -- The answer to the prompt of a list of matches: none of them.
  vim.api.nvim_feedkeys('\r', 'nt', false)
  local ok, res = pcall(vim.api.nvim_exec2, cmd, { output = true })
  while f.getchar(0) ~= 0 do end
  return ok and res.output or ('ERR ' .. tostring(res))
end
for _, name in ipairs({ 'a.c', 'b.c', 'c.c' }) do
  f.writefile({ 'int x;', 'foo(1) {', 'int foo;', 'Foo bar', 'last $x /y/ line' }, name)
end
local one = {
  '!_TAG_FILE_SORTED\t0\t/x/',
  'foo\ta.c\t/^foo(1) {$/;"\tf\tline:2\tfile:',
  'foo\ta.c\t/^foo(1) {$/;"\tf\tline:2\tfile:',
  'foo\tb.c\t/^int foo;$/;"\tkind:v\ttyperef:typename:int\tuser_data:u1',
  'foo\tc.c\t3',
  'foo\tc.c\t3;"\tv\tfile:',
  'Foo\tb.c\t4;"\tsignature:(int a, char b)\tkind:p',
  'Foo\ta.c\t?^Foo bar$?;"\tuser_data:u2\tf',
  'foo\tb.c\t2;/foo/;"\tm\tclass:A\\B:c',
  'foo\tb.c\tcall cursor(2, 1)|;"\tx\tname:dup\tcmd:dup',
  'foo\tc.c\t/last $x \\/y\\/ line/;"\t\tk',
  'foo\tc.c\t/no end;"\tz',
  'foo\tc.c\t/a\\tb\tc/;"\t',
  'foo\tc.c\t/one\2two/;"\tq',
  'foo\tc.c\t/one\2six/;"\tq',
  'foo\tc.c\t5;"',
  'foo\tc.c\t5\r',
  'foobar\tb.c\t/^\t  int  foo;$/;"\t\xc3\xa9\tnote:\xe6\x97\xa5\xe6\x9c\xac',
  'foobaz\tnone.c\t1;"\tf',
  ('w'):rep(70) .. '\ta.c\t1;"\tf\taccess:' .. ('long '):rep(40),
  'x\1y\ta.c\t1',
}
f.writefile(one, 'tags')
f.writefile({ one[2], one[4], 'foo\ta.c\t3;"\tv', 'FOO\ta.c\t1' }, 'tags2')
f.writefile({ one[1], one[2], one[4], 'foo\ta.c\t3;"\tv', 'FOO\ta.c\t1' }, 'tags3')
f.writefile({ 'foo\ta.c\t1', 'foo\tb.c', 'foo\tc.c\t1' }, 'bad1')
f.writefile({ 'foo\ta.c\t1', 'foo' }, 'bad2')
f.writefile({ 'foo\ta.c\t', 'foo\tb.c\t2' }, 'bad3')
f.writefile({ '!_TAG_FILE_SORTED\t1\t/x/', 'zoo\ta.c\t1', 'foo\ta.c\t1', 'abc\ta.c\t1' }, 'unsorted')
local many = { '!_TAG_FILE_SORTED\t1\t/x/' }
for i = 1, 700 do many[#many + 1] = ('n%05d\ta.c\t%d;"\tf'):format(math.floor(i / 2), i % 5 + 1) end
f.writefile(many, 'many')

local names = { 'foo', '^foo', '^foo$', 'Foo', '\\cfoo', '\\<foo\\>', '.', 'www', 'x\1y', 'nothing', '\\(', 'foo@en', '~' }
for _, tags in ipairs({ 'tags', 'tags2,tags', 'tags,tags3', 'bad1', 'bad2,tags', 'bad3', 'unsorted', 'many', 'absent' }) do
  vim.o.tags = tags
  for _, case in ipairs({ 'followic', 'ignore', 'match', 'smart', 'followscs' }) do
    vim.o.tagcase = case
    for _, name in ipairs(names) do
      for _, file in ipairs({ false, 'c.c' }) do
        local list = { pcall(f.taglist, name, file and f.fnamemodify(file, ':p') or nil) }
        if tags == 'many' and list[1] then list[2] = { #list[2], list[2][1], list[2][#list[2]] } end
        add(tags, case, name, file, list, vim.v.errmsg)
        vim.v.errmsg = ''
      end
    end
  end
end

vim.o.tagcase = 'followic'
for _, tags in ipairs({ 'tags', 'tags3,tags', 'bad3' }) do
  vim.o.tags = tags
  for _, columns in ipairs({ 80, 40, 200 }) do
    vim.o.columns = columns
    for _, name in ipairs({ 'foo', '/^foo', '/foobar', ('w'):rep(70), 'none' }) do
      vim.cmd('silent! %bwipe! | silent edit b.c')
      add('tselect', tags, columns, name, try('tselect ' .. name))
      add(try('tags'), f.bufname(), f.line('.'))
      vim.cmd('silent! %bwipe! | silent edit c.c')
      add('ltag', tags, name, try('ltag ' .. name), f.getloclist(0, { title = 1, items = 1 }).title,
        vim.tbl_map(function(i) return { f.bufname(i.bufnr), i.lnum, i.pattern, i.text, i.valid } end, f.getloclist(0)))
    end
  end
end
vim.o.columns = 80

vim.o.tags = 'tags'
for _, first in ipairs({ 'foo', '/^foo', 'foobaz' }) do
  vim.cmd('silent! %bwipe! | silent edit a.c')
  for _, cmd in ipairs({ 'tag ' .. first, 'tnext', 'tnext', '3tnext', 'tprevious', 'tlast', 'tnext', 'tfirst', 'tprevious',
    '4tag ' .. first, 'silent! edit b.c', 'tnext', 'tjump foobar', 'pop', 'tag', 'ptag ' .. first, 'ptnext', 'pclose', 'pop 9' }) do
    add(cmd, try(cmd), f.bufname(), f.getcurpos(), f.gettagstack().curidx, #f.gettagstack().items,
      vim.tbl_map(function(i) return { i.tagname, i.matchnr, i.user_data or '' } end, f.gettagstack().items))
  end
end

-- An autocommand replaces the matches while a jump still uses them.
vim.cmd('silent! %bwipe! | silent edit a.c')
local inside = false
vim.api.nvim_create_autocmd('BufReadPost', { pattern = 'c.c', callback = function()
  if inside then return end
  inside = true
  add('nested', try('silent tag foobar'))
  inside = false
end })
for _, cmd in ipairs({ 'tag /foo', '4tnext', 'tnext', 'tnext', 'tprevious', 'tfirst', 'tlast' }) do
  add(cmd, try(cmd), f.bufname(), f.line('.'), #f.gettagstack().items)
end
vim.cmd('autocmd! BufReadPost')

for _, tags in ipairs({ 'tags', 'tags2,tags', 'tags3,tags', 'many' }) do
  vim.o.tags = tags
  for _, pat in ipairs({ 'foo', '/foo', '/^Foo', 'n000', '' }) do
    add('complete', tags, pat, complete(pat, 'tag'), complete(pat, 'tag_listfiles'))
  end
end
vim.o.tags = 'tags3,tags'
for _, full in ipairs({ false, true }) do
  vim.o.showfulltag = full
  for _, mode in ipairs({ '', '\24\14' }) do
    vim.cmd('silent! %bwipe! | enew!')
    vim.o.completeopt = 'menuone,noselect'
    local keys = vim.api.nvim_replace_termcodes('ifoo<C-x><C-]><C-r>=SaveItems()<CR>', true, false, true)
    _G.items = nil
    vim.cmd([[function! SaveItems()
      let g:items = map(complete_info(['items']).items, {_, v -> v.word})
      return ''
    endfunction]])
    vim.api.nvim_feedkeys(keys .. mode, 'xt', false)
    add('insert', full, mode, vim.g.items, f.getline(1, '$'))
  end
end

-- Help tags of two languages: the names and their order come from the search, the rank from the subject.
f.mkdir('rt/doc', 'p')
local subjects = { 'help', 'help-x', ':help', 'o_v', 'v_o', 'i_CTRL-X', 'CTRL-X', "'tags'", "'tag'", ':s', ':sort', ':s_c', 'E426',
  'a', 'A', 'ab', 'abc', 'usr_01.txt', '*', '/\\*', 'word', 'words', 'Word', 'sword', 'password' }
table.sort(subjects)
for _, file in ipairs({ { 'tags', 'one.txt' }, { 'tags-ja', 'one.jax' }, { 'tags-de', 'one.dex' } }) do
  local text, tags = {}, {}
  for i, subject in ipairs(subjects) do
    text[i] = '*' .. subject .. '*'
    if file[1] ~= 'tags-de' or i % 3 == 0 then
      tags[#tags + 1] = subject .. '\t' .. file[2] .. '\t/*' .. f.escape(subject, '/\\') .. '*'
    end
  end
  f.writefile(text, 'rt/doc/' .. file[2])
  f.writefile(tags, 'rt/doc/' .. file[1])
end
f.writefile({ 'help' }, 'rt/doc/help.txt')
vim.o.runtimepath = vim.uv.cwd() .. '/rt'
vim.o.helpfile = vim.uv.cwd() .. '/rt/doc/help.txt'
for _, languages in ipairs({ '', 'ja', 'de,ja', 'en,de' }) do
  vim.o.helplang = languages
  for _, subject in ipairs({ 'help', 'o_v', 'CTRL-X', "'tags'", "'t", ':s', 'a', 'A', 'word', 'word@ja', 'ab@de', 'zzzz', '*', '\\*',
    'E4', 'usr', '' }) do
    add('help', languages, subject, complete(subject, 'help'))
    add(try('help ' .. subject), f.expand('%:t'), f.getline('.'))
    add(try('help word'), f.expand('%:t'), try('tag a'), f.expand('%:t'), f.getline('.'), f.taglist('^ab'))
    vim.cmd('silent! helpclose')
  end
end

local results = {
  { { name = 'foo', filename = 'a.c', cmd = '2' } },
  { { name = 'foo', filename = 'a.c', cmd = '/^int/', kind = 'k', user_data = 'mine', extra = 'e:f', num = 3 },
    { name = 'foo', filename = 'a.c', cmd = '/^int/', kind = 'k' }, { name = 'foo', filename = 'b.c', cmd = '1\0022' } },
  { { name = 'foo', filename = 'a.c', cmd = '2' }, { name = 'foo' } },
  { { name = 'foo', filename = 'a.c', cmd = '2' }, 7 },
  {},
  vim.NIL,
  'text',
}
for i, result in ipairs(results) do
  local seen = {}
  _G.Tagfunc = function(pat, flags, info)
    seen[#seen + 1] = { pat, flags, info.buf_ffname and f.fnamemodify(info.buf_ffname, ':t'), info.user_data }
    return result
  end
  vim.cmd('silent! %bwipe! | silent edit c.c')
  vim.bo.tagfunc = 'v:lua.Tagfunc'
  add('tagfunc', i, { pcall(f.taglist, 'foo') }, try('tselect foo'), try('tag foo'), f.bufname(), f.line('.'))
  add(complete('foo', 'tag'), try('ltag foo'), #f.getloclist(0), seen, vim.v.errmsg)
  vim.v.errmsg = ''
end
local cwd = vim.uv.cwd()
local answers = vim.json.encode(out)
local file = assert(io.open(vim.env.HOME .. '/answers', 'wb'))
file:write((answers:gsub(vim.pesc((cwd:gsub('/', '\\/'))), 'CWD'):gsub(vim.pesc(cwd), 'CWD')))
file:close()
"""


def run(binary):
    with TemporaryDirectory(prefix="tag-matches-") as tmp:
        home, work = Path(tmp).resolve() / "home", Path(tmp).resolve() / "work"
        home.mkdir(), work.mkdir()
        script = home / "probe.lua"
        script.write_text(PROBE, encoding="utf-8")
        done = subprocess.run(
            [str(binary), "--clean", "-n", "-i", "NONE", "--headless", "-l", str(script)],
            cwd=work, env=editor_env(binary, home, NAME="one"), capture_output=True, timeout=120,
        )
        assert done.returncode == 0, f"{binary}: rc {done.returncode} {done.stderr[-400:]!r}"
        return json.loads((home / "answers").read_bytes().decode("utf-8", "backslashreplace"), strict=False)


def main():
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    got, want = run(binary), run(oracle_path())
    if sys.platform == "linux":
        print("tag_matches_parity: in 6 answers rvim is compared with nvim on macOS: the match has no search command, "
              "and nvim looks for the text that is in the unused memory")
        for row in want:
            if row[:2] == ["ltag", "bad3"] and row[2] in ("foo", "/^foo"):
                row[3] = "ERR nvim_exec2(), line 1: Vim(ltag):E35: No previous regular expression"
    different = [(a, b) for a, b in zip(got, want, strict=True) if a != b]
    for a, b in different[:10]:
        print(f"  rvim {str(a)[:1500]}\n  nvim {str(b)[:1500]}")
    assert not different, f"{len(different)} of {len(want)} answers differ"
    print(f"PASS: tag_matches_parity ({len(want)} answers)")


if __name__ == "__main__":
    main()
