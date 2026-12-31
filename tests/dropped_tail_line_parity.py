#!/usr/bin/env python3
"""The last line of a file whose end cannot be converted is that of nvim (++bad=drop).

nvim ends the text at the bytes that are dropped, but keeps them in the length of the line: the
next line starts later (line2byte()), the text, wordcount() and every command stop at the NUL.
rvim counted the dropped bytes, one byte and one character too many for an odd number of bytes in
a ucs-2 file, and never came back from wordcount() when two were left of a ucs-4 file.

Whatever replaces the line leaves the dropped bytes out. rvim kept them after `i`, `A`, `r`, `:s` and
nvim_buf_set_text(), and `:s/$/y/` put its text behind the NUL, where nothing shows it.

What reads the line ends at the NUL too. In rvim `y$P` put the dropped bytes in front of the line and so
lost all of it, `:v/a$/d` deleted a line that ends in "a", vimgrep gave an empty text and charcol('$')
counted the dropped bytes. The internal diff got bytes behind the last line that nobody had written, one
line more than the buffer has. That nvim does too, so the diff is compared with that of the same text
without a dropped tail, and only the external one with nvim.

A UTF-16 file that starts with the second half of a pair: ++bad=keep gives U+10000 and more, as for one behind
any other word (#892). rvim gave the bytes of the half, which are no UTF-8.

A line has two lengths: all its bytes, which line2byte() and nvim_buf_get_lines() count, and its text up
to the NUL, which is written, searched, moved over and told to on_bytes as deleted. EDITS runs every kind
of edit with listeners, in a small file and in the store of large files, and READS what reads or moves over
the line (#890, #891, #871). rvim wrote `abc<00><95>` from the store of large files, told `1d` as 6 bytes
instead of 4, deleted the whole line with `dw`, gave the dropped bytes to
system({buffer}) and to i_CTRL-X_CTRL-L, and 'hlsearch' for `$` ran into 'redrawtime' and switched itself off.
"""

import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from itertools import zip_longest
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local out, fn = {}, vim.fn
vim.cmd('set nofsync')
local data = { 'a', '\0a', '\0a\0', '\0a\0b\0', '\0a\0b\n', '\0a\0b\0\nc', '\0\0\0a\0\0', '\0\0\0a\0\0\0b\0\0\0',
  '\0\0\0a\n\200', 'ab\255c\n\200', '\0a\216', '\0a\216\0', '\0a\0\n\216\0', 'a\n\195', 'ab\r\n\0', '\0\n\0', '\0 \0a \0',
  ('\0a'):rep(700) .. '\0', '\220\0\0a', '\0\220a\0', '\220\1\220\2\0b', ('\0a\0 '):rep(3000) .. '\n' }
local commands = { '', 'normal! $x', 'normal! yyp', 'normal! dd', 'normal! g~~', 'normal! >>',
  'normal! J', 'normal! wb', 'copy .', 'normal! vy', 'normal! v$gJ', 'retab', 'left 2', 'normal! D',
  'normal! gqq', 'normal! ga', 'normal! g8', 'undo 0', 'normal! xu', "call search('b')", 'normal! viwd' }
local edits = { 'normal! Ax', 'normal! ix', 'normal! rx', 'normal! Ryy', 'normal! \22$Ax', 'normal! \22Ix', 'normal! \22rx', 'normal! Axu',
  's/$/y/', 's/a/bb/', 's/a//g', 's/.*/&&/', 's/$/\\r/', 's/a/x\\ry/', 'g/a/s//Q/', 'normal! ggvGJ', 'r in', 'sort',
  'normal! y$P', 'normal! $yl$p', 'normal! gg\22G$yP', 'v/a$/d', 'g/a$/d', 'v/a/d', 'g/b/d', 'g/^a$/d', '%yank|put',
  'let g:r = [charcol("$"), getcharpos("."), setcharpos(".", [0, line("$"), 9, 0]), getpos("."), virtcol("$"), prevnonblank("$")]',
  'silent! vimgrep /.$/gj % | let g:r = map(getqflist(), "[v:val.lnum, v:val.col, v:val.end_col, v:val.text]")',
  'lua vim.api.nvim_buf_set_text(0, -1, 0, -1, 0, { "z" })', 'lua vim.api.nvim_buf_set_text(0, -1, 0, -1, 0, { "z", "w" })' }
local all = vim.list_extend(vim.list_slice(commands), edits)
local edited = { ['ucs-2'] = true, ['ucs-4'] = true, ['utf-8'] = true }
local part, parts = tonumber(vim.env.PART), tonumber(vim.env.PARTS)
for i, bytes in ipairs(data) do if i % parts == part then
  local file = assert(io.open('in', 'wb'))
  file:write(bytes)
  file:close()
  for _, encoding in ipairs({ 'ucs-2', 'ucs-2le', 'utf-16', 'utf-16le', 'ucs-4', 'ucs-4le', 'utf-8', 'latin1' }) do
    for _, bad in ipairs({ 'drop', 'keep', 'X' }) do
      for _, command in ipairs(bad ~= 'drop' and { '' } or edited[encoding] and #bytes < 99 and all or commands) do
        vim.cmd(('silent! edit! ++enc=%s ++bad=%s in'):format(encoding, bad))
        vim.g.r = nil
        vim.cmd('silent! ' .. command)
        local last, count = fn.line('$'), fn.wordcount()
        local text = fn.getline(last)
        out[#out + 1] = table.concat({ i, encoding, bad, command, last, fn.line2byte(last + 1), count.bytes, count.chars,
          count.words, count.cursor_bytes, fn.col('$'), #text, fn.strchars(text), fn.strtrans(text):sub(1, 40),
          fn.strtrans(fn.execute('normal! g\7')), fn.strtrans(fn.string(vim.g.r)) }, ' | ')
        vim.cmd('silent! write! back')
        out[#out + 1] = '  written ' .. fn.sha256(fn.string(fn.readblob('back')))
      end
    end
  end
end end
fn.writefile(out, vim.env.OUT)
vim.cmd('qa!')
"""

# Rows `internal`: the diff of texts with a dropped tail, then that of the same texts without it.
DIFF = r"""
local out, fn, api = {}, vim.fn, vim.api
vim.cmd('set nofsync nofoldenable columns=60 lines=12')
local function look(option, texts)
  vim.cmd('silent! %bwipe! | silent! only')
  vim.o.diffopt = option
  local wins, got = {}, {}
  for i, text in ipairs(texts) do
    local file = assert(io.open('f' .. i, 'wb'))
    file:write(text)
    file:close()
    if i > 1 then vim.cmd('silent rightbelow vsplit') end
    vim.cmd('silent edit ++enc=utf-8 ++bad=drop f' .. i)
    wins[i] = api.nvim_get_current_win()
  end
  -- so that new memory is not empty
  for n = 1, 30 do for _ = 1, 9 do fn.setreg('a', ('Q\nZ'):rep(20):sub(1, n)) end end
  vim.cmd('windo diffthis')
  vim.cmd('redraw')
  for _, win in ipairs(wins) do
    api.nvim_win_call(win, function()
      for line = 1, fn.line('$') + 1 do
        local row = { fn.diff_filler(line) }
        for col = 1, #fn.getline(line) do row[#row + 1] = fn.diff_hlID(line, col) end
        got[#got + 1] = table.concat(row, ',')
      end
    end)
  end
  for row = 1, 6 do
    local line = ''
    for col = 1, 60 do line = line .. fn.screenstring(row, col) end
    got[#got + 1] = line
  end
  api.nvim_set_current_win(wins[1])
  vim.cmd('silent! %diffput')
  got[#got + 1] = vim.inspect(fn.getbufline(api.nvim_win_get_buf(wins[2]), 1, '$'))
  return fn.sha256(table.concat(got, '\n')) .. table.concat(got, '|'):gsub('%s+', ' ')
end
local tail = '\xed\x95'
for _, option in ipairs({ '', ',icase', ',iwhite', ',linematch:60', ',inline:simple', ',inline:char', ',inline:word' }) do
  for _, texts in ipairs({ { 'one\nabc%', 'one\nabc\n' }, { 'one\nabc%', 'one\nabc%' }, { 'one\nabc%', 'one\nabd\n' },
    { 'one\nabd', 'one\nab d%' }, { 'abc%', 'x\nabc\n' }, { 'a b\nc%', 'a B\nC%' } }) do
    local with, without = {}, {}
    for i, text in ipairs(texts) do
      with[i], without[i] = text:gsub('%%', tail), text:gsub('%%', '\n')
    end
    for _, kind in ipairs({ 'internal', 'external' }) do
      local options = (kind == 'internal' and 'internal,filler' or 'filler') .. option
      local name = kind .. ' ' .. vim.inspect(texts) .. option .. ' '
      out[#out + 1] = name .. look(options, with)
      if kind == 'internal' then out[#out + 1] = name .. look(options, without) end
    end
  end
end
fn.writefile(out, vim.env.OUT)
vim.cmd('qa!')
"""

EDITS = r"""
local out, fn, api = {}, vim.fn, vim.api
vim.cmd('set nofsync noswapfile')
local function esc(s) return (s:gsub('[%z\1-\31\127-\255]', function(c) return ('<%02x>'):format(c:byte()) end)) end
local function str(v)
  if type(v) ~= 'table' then return esc(tostring(v)) end
  return '(' .. table.concat(vim.tbl_map(str, v), ',') .. ')'
end
local function write(name, text) local f = assert(io.open(name, 'wb')) f:write(text) f:close() end
local function read(name) local f = assert(io.open(name, 'rb')) local t = f:read('*a') f:close() return t end
local commands = vim.split([[
d|d 2|%d|1,.d|normal! ddp|normal! yyP|normal! Az|normal! Cz|normal! R12|normal! >>|normal! J|normal! kgJ|normal! dw|normal! gww
normal! vjd|normal! d0|normal! y$P|normal! y$jp|normal! v$y$p|normal! cchello|normal! g??|j|-1,.j!|%j|m0|m$|1m.|t.|0r in|.!cat
sort|%sort!|2,$uniq!|s/a/XYZ/|s/$/!/|s/a/x\ry/|%s/\n//|-1,.s/\n/+/|%s/c$/&&/|g/a/d|v/c$/d|left 3|normal! gqq|normal! \<C-V>jx
normal! \<C-V>j$Aq|normal! i\<CR>|normal! A\<C-W>|normal! ddkU|set ff=dos|call setline(".", "new")|call setline(".", getline("."))
call append(0, getline("."))|call deletebufline("", line("."))|call setbufline("", ".", ["1","2","3"])|normal! ggdG
lua vim.api.nvim_buf_set_lines(0, r, r + 1, true, { "new" })|lua vim.api.nvim_buf_set_lines(0, r, r + 1, true, {})
lua vim.api.nvim_buf_set_text(0, r, 0, r, 0, { "zz", "y" })|lua vim.api.nvim_put({ "zz", "y" }, "c", true, true)
]], '[|\n]', { trimempty = true })
local big, part, parts = vim.env.KIND == 'big', tonumber(vim.env.PART), tonumber(vim.env.PARTS)
local rows = {}
for i = 1, big and 300 or 2 do rows[i] = ('line %d c def'):format(i) end
write('text', table.concat(rows, '\n') .. '\n')
write('in', 'one\ntwo\n')
local n = 0
for t, tail in ipairs({ 'abc\237\149', 'def abc\195', '\237\149' }) do
  write('bad', tail)
  for _, at in ipairs({ 0, #rows }) do for _, command in ipairs(commands) do
    n = n + 1
    if n % parts == part then
      vim.cmd('silent! %bwipe! | set ff=unix | silent! e! text')
      vim.cmd(('silent %dr ++enc=utf-8 ++bad=drop bad'):format(at))
      r = fn.line('.') - 1
      local ns, row = api.nvim_create_namespace('x'), {}
      api.nvim_buf_set_extmark(0, ns, r, 1, { end_row = r, end_col = 1, strict = false })
      api.nvim_buf_attach(0, false, { utf_sizes = n % 2 == 0,
        on_lines = function(_, _, _, ...) row[#row + 1] = 'L' .. str({ ... }) end,
        on_bytes = function(_, _, _, ...) row[#row + 1] = 'B' .. str({ ... }) end })
      local function state()
        local offsets = {}
        for line = math.max(1, r), fn.line('$') + 1 do offsets[#offsets + 1] = fn.line2byte(line) end
        vim.cmd('silent! keepalt noautocmd w! new')
        row[#row + 1] = str({ fn.sha256(str(offsets)), fn.getpos('.'), fn.getpos("'["), fn.getpos("']"), fn.getline(r, r + 3),
          api.nvim_buf_get_extmarks(0, ns, 0, -1, {}), #read('new'), fn.sha256(read('new')) })
      end
      state()
      vim.cmd('silent! ' .. command:gsub('\\<[%w-]+>', function(k) return api.nvim_replace_termcodes(k:sub(2), true, true, true) end))
      state()
      for _, back in ipairs({ 'undo', 'redo', 'undo' }) do vim.cmd('silent! ' .. back) state() end
      out[#out + 1] = str({ vim.env.KIND, t, at, command }) .. ' ' .. table.concat(row, ' ')
    end
  end end
end
fn.writefile(out, vim.env.OUT)
vim.cmd('qa!')
"""

# `f)` and `tb` are not here: nvim never comes back from them on such a line. Nor are `is` and `as`: nvim
# keeps the column of the cut line in the line behind it and reads there past the end of the text.
READS = r"""
local out, fn, api = {}, vim.fn, vim.api
vim.cmd('set nofsync noswapfile lines=12 columns=60 nomore')
local function write(name, text) local f = assert(io.open(name, 'wb')) f:write(text) f:close() end
local motions = { '3l', '99l', '$l', '99lx', '99li!', '$', 'g_', 'gM', 'w', 'e', 'b', 'ge', 'E', '$%', '$h', '$b', '$ge', 'j$', 'zj', '99|', '30go', 'viw', 'vaw', 'vip', 'vit', 'va"', 'v$', '\22$', 'v$o', 'vg_', 'vE', '$viw', '$vaw', '/$\r', '?$\r', '/.$\r', '/x*$\r', '/b/e\r', '/$/s-1\r', '$?.\r',
  'o\24\12', 'o\24\12\24\12', 'oa\14', 'oa\24\14', 'o\5\5\5\5\5', 'A\20', 'A\15b', 'A\15$x', 'A\15$!', 'A\15h x', 'A\23\23', 'A\21', 'wgww', '$pgww' }
local exprs = { 'getregion(getpos("0"), getpos("$"))', 'virtcol("$")', 'col("$")', 'charcol("$")', 'searchpos("$", "cn")', 'searchpos("$", "bcn")',
  'searchcount({"pattern": "$"}).total', 'matchbufline("", "$", 1, "$")', 'spellbadword()', 'expand("<cWORD>")', 'execute("%list")', 'execute("%#")',
  'execute("normal! g\7")', 'execute("normal! g8")', 'wordcount()', 'systemlist("cat", bufnr())', 'nvim_win_text_height(0, {})',
  'nvim_buf_get_lines(0, 0, -1, 0)', 'nvim_buf_get_text(0, 0, 0, -1, -1, {})', 'nvim_buf_get_offset(0, line("$"))', 'getbufline("", 1, "$")',
  'nvim_eval_statusline("%c %v %o %O %b %B %l %P %V", {})', 'nextnonblank(2)' }
local screens = { '', 'set list listchars=eol:$,trail:-', 'set fdm=marker', 'syntax on | syntax match X /b.*/', 'let @/ = "$" | set hlsearch',
  'let @/ = "\\w*$" | set hlsearch', 'set virtualedit=all', 'call matchadd("Search", ".$")' }
write('text', 'def abc\n\taaa (b) c\n')
for t, tail in ipairs({ 'abc\237\149', 'def (abc) {a}. Xb \195', '\237\149', '\t{{{1 if (x)\240\159', '   \195', '<b>x</b> "q" one\195' }) do
  write('bad', tail)
  for _, at in ipairs({ 0, 1, 2 }) do
    local function open()
      vim.cmd('silent! %bwipe! | syntax off | set all& nofsync noswapfile lines=12 columns=60 nomore | let @/ = ""')
      vim.cmd(('silent! e! text | silent %dr ++enc=utf-8 ++bad=drop bad'):format(at))
      fn.setreg('"', 'reg')
    end
    local function say(what, got) out[#out + 1] = vim.inspect({ t, at, what, got }):gsub('%s+', ' ') end
    for _, keys in ipairs(motions) do
      open()
      vim.cmd('silent! normal! ' .. keys)
      say(keys, { fn.getpos('.'), fn.getpos('v'), fn.mode(), fn.getpos("']"), fn.getline(1, '$'), fn.line2byte(fn.line('$') + 1) })
      vim.cmd('normal! \27')
    end
    open()
    for _, expr in ipairs(exprs) do say(expr, { pcall(api.nvim_eval, expr) }) end
    vim.cmd('normal! $')
    for _, expr in ipairs(exprs) do say('$ ' .. expr, { pcall(api.nvim_eval, expr) }) end
    vim.cmd('silent write !cat > pipe')
    say('write !cat', fn.sha256(fn.string(fn.readblob('pipe'))))
    for _, set in ipairs(screens) do
      open()
      vim.cmd(set .. ' | redraw!')
      local cells = {}
      for row = 1, 4 do for col = 1, 40 do cells[#cells + 1] = fn.screenstring(row, col) .. (fn.screenattr(row, col) > 0 and "'" or '') end end
      say(set, table.concat(cells))
    end
  end
end
fn.writefile(out, vim.env.OUT)
vim.cmd('qa!')
"""

# What insert completion offers from a buffer with such a line: this one, one in a window, a hidden one; with 3000
# lines more a list of its words is made in the background (#990).
COMPLETE = r"""
local out, fn, api = {}, vim.fn, vim.api
vim.cmd('set nofsync noswapfile hidden completeopt=menuone infercase')
local tails = { 'hello\240\170\181', 'hello wor\237\149', 'hel l\195', 'h\195\169llo\237\149', '\237\149', 'hello#define hex\195' }
local where = {
  ['.'] = function(at) vim.cmd('%d | silent ' .. at .. 'r ++enc=utf-8 ++bad=drop bad') end,
  w = function() vim.cmd('silent e! ++enc=utf-8 ++bad=drop bad | botright new') end,
  b = function() vim.cmd('silent e! ++enc=utf-8 ++bad=drop bad | enew') end,
}
local keys = { '\14', '\16', '\24\14', '\24\16', '\24\12', '\24\t', '\24\4', '\24\22' }
local offered
api.nvim_create_autocmd('CompleteChanged', { callback = function() offered = offered or fn.complete_info({ 'items' }).items end })
for t, tail in ipairs(tails) do for _, lines in ipairs({ 0, 3000 }) do
  local file = assert(io.open('bad', 'wb'))
  for i = 1, lines do file:write('line', i, ' x\n') end
  file:write(tail) file:close()
  for source, open in vim.spairs(where) do for _, words in ipairs({ '@,48-57,_,192-255', '@,48-57,_,128-255', '@' }) do
    vim.cmd('silent! only | silent! %bwipe!')
    vim.go.iskeyword = words
    open(0)
    for _, buffer in ipairs(api.nvim_list_bufs()) do vim.bo[buffer].iskeyword = words end
    vim.bo.complete = source
    for _, start in ipairs({ '', 'h', 'hel', 'x' }) do for _, key in ipairs(keys) do
      if lines == 0 or start == 'hel' then
        offered = nil
        api.nvim_buf_set_lines(0, 0, 0, false, { '' })
        fn.cursor(1, 1)
        api.nvim_feedkeys('i' .. start .. key .. key .. '\25\27', 'tx', false)
        local items = vim.tbl_map(function(item) return { item.word, item.menu } end, vim.list_slice(offered or {}, 1, 5))
        out[#out + 1] = vim.inspect({ 'complete', t, lines, source, words, start, key, #(offered or {}), items, fn.getline(1) }):gsub('%s+', ' ')
        api.nvim_buf_set_lines(0, 0, 1, false, {})
      end
    end end
  end end
end end
fn.writefile(out, vim.env.OUT)
vim.cmd('qa!')
"""

PARTS = 8
SECONDS, MEGABYTES = 120, 512
# So that the file of a few kilobytes is in the store of large files.
LARGE = {"big": {"RVIM_LARGE_FILE_THRESHOLD": "100"}}


def run(binary: str, script: str, part: int = 0, kind: str = "small") -> list[str]:
    """The rows that `script` writes. An editor that takes too long, or too much memory, is ended: the
    diff of two dropped tails took all there was."""
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "t.lua").write_text(script)
        with (home / "log").open("wb") as log:
            editor = subprocess.Popen(
                [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua"], cwd=home,
                env=editor_env(binary, home, OUT=str(home / "out"), PART=str(part), PARTS=str(PARTS), KIND=kind, **LARGE.get(kind, {})),
                stdin=subprocess.DEVNULL, stdout=log, stderr=log,
            )  # fmt: skip
            limit = time.monotonic() + SECONDS
            try:
                while editor.poll() is None:
                    ps = subprocess.run(["ps", "-o", "rss=", "-p", str(editor.pid)], capture_output=True, text=True)
                    memory = int(ps.stdout.strip() or 0) // 1024
                    if memory > MEGABYTES:
                        return [f"the editor takes {memory} MB"]
                    if time.monotonic() > limit:
                        return [f"the editor is not done after {SECONDS} s"]
                    time.sleep(0.03)
            finally:
                if editor.poll() is None:
                    editor.kill()
                editor.wait()
        out = home / "out"
        if not out.exists():
            return [f"no result, exit {editor.returncode}: {(home / 'log').read_text(errors='replace')[-900:]}"]
        return out.read_text(errors="replace").splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    nvim = str(oracle_path())
    jobs = [(EDITS, part, kind) for part in range(PARTS) for kind in ("small", "big")]
    jobs += [(READS, 0), (COMPLETE, 0)] + [(SCRIPT, part) for part in range(PARTS)] + [(DIFF, 0)]
    with ThreadPoolExecutor(4) as pool:
        ours, theirs = (list(pool.map(lambda job: run(binary, *job), jobs)) for binary in (rvim, nvim))
    diff, diff_want = ours.pop(), theirs.pop()
    rows, failures = sum(map(len, theirs)), 0
    assert rows > 14000, [part[-1] for part in theirs]
    # Row by row in each part: an editor that ends early leaves one row in place of its part.
    for got, want in zip(ours, theirs):
        for mine, nvims in zip_longest(got, want):
            if mine != nvims:
                failures += 1
                if failures <= 40:
                    print(f"FAIL rvim {mine}\n     nvim {nvims}")
    internal = [row for row in diff if row.startswith("internal")]
    pairs = list(zip(internal[::2], internal[1::2]))
    pairs += [(ours, theirs) for ours, theirs in zip(diff, diff_want) if ours.startswith("external")]
    assert len(diff_want) == 126, diff_want[-1]
    if len(diff) != 126:
        failures += 1
        print("FAIL diff", diff[-1])
    for ours, theirs in pairs:
        if ours != theirs:
            failures += 1
            print(f"FAIL diff {ours}\n     want {theirs}")
    print(f"files with an end that cannot be converted: {rows} rows, {failures} differ")
    return failures != 0


if __name__ == "__main__":
    sys.exit(main())
