#!/usr/bin/env python3
# mode: headless (the character table, cell widths and the positions that follow from them)
"""The cells, the class and the shown text of every character are those of nvim 0.12.6.

Every byte value alone and as a character, and texts with tabs, controls, wide, composing, emoji and
invalid characters: strwidth(), strdisplaywidth(), strtrans(), charclass(), the pattern classes, for
values of 'isprint', 'isident', 'isfname', 'iskeyword' (valid and not), 'display', 'ambiwidth',
'emoji' and setcellwidths(); virtcol(), screenpos(), the screen itself and cursor motions with
'tabstop', 'vartabstop', 'showbreak', 'breakindent', 'linebreak' and 'list'; block registers, open
line with aligned comments, messages, the command-line menu, titles and errors that show a byte.

Usage: character_width_table_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PROBE = r"""
vim.g.clipboard = { name = 'fake', copy = { ['+'] = function() end, ['*'] = function() end }, paste = { ['+'] = function() return {} end, ['*'] = function() return {} end } }
local fn, api, out = vim.fn, vim.api, {}
local function show(v)
  return (type(v) == 'string' and v or vim.inspect(v, { newline = '', indent = '' })):gsub('[%z\1-\31\127-\255]', function(c) return ('\\x%02x'):format(c:byte()) end)
end
local function note(tag, ...)
  local parts = {}
  for i = 1, select('#', ...) do parts[i] = (show((select(i, ...)))) end
  out[#out + 1] = tag .. ' = ' .. table.concat(parts, ' | ')
end
local function try(tag, f, ...)
  local ok, err = pcall(f, ...)
  note(tag, ok, ok and '' or tostring(err):gsub('^.-(E%d+:)', '%1'))
end

local texts = {
  tab = 'a\tb\t\tc', ctrl = '\1\27x\127y\r\n', hangul = '한글 text 가나다', hangul_tab = '가\t나\t다', latin = 'é à ñ e\u{301}x',
  compose = 'e\u{301}\u{302}\u{303}z', compose_first = '\u{301}a', emoji = '😀 ☺ ☺\u{fe0f} ❤ ❤\u{fe0f}x', zwj = '👨\u{200d}👩\u{200d}👧b', flags = '🇰🇷🇺🇸🇰',
  ambiguous = '±α─■…', unprintable = 'a\u{200b}b\u{2028}\u{feff}\u{fffe}', c1 = '\u{80}\u{9f}\u{a0}\u{ad}\u{ff}', invalid = 'a\xffb\x80\xc3(\xe2\x82', invalid_mid = '\xe2x\u{301}\xf0\x9f\x98y',
  overlong = 'a\xc1\x81\xe0\x80\xafb', long_form = '\xf8\x88\x80\x80\x80\xfc\x84\x80\x80\x80\x80q', surrogate = '\xed\xa0\x80\xed\xb0\x80', arabic = '\u{644}\u{627}\u{628} \u{644}\u{622}', digits = '1' .. '\u{20e3}' .. ' 1\u{fe0f}\u{20e3}', keycap_end = '2\u{fe0f}', wide_vs = '\u{fe0f}\u{fe0f}가\u{fe0f}',
}
local names = vim.tbl_keys(texts)
table.sort(names)

local function widths(tag, all)
  if all then
    local row = {}
    for b = 1, 255 do
      for i, s in ipairs({ string.char(b), fn.nr2char(b) }) do
        row[#row + 1] = ('%d.%d:%d,%d,%d,%s,%d,%s%s%s%s'):format(b, i, fn.strwidth(s), fn.strdisplaywidth(s), fn.strdisplaywidth(s, 5), show(fn.strtrans(s)), fn.charclass(s),
          fn.match(s, [[\i]]), fn.match(s, [[\k]]), fn.match(s, [[\f]]), fn.match(s, [[\p]]))
      end
      if b % 16 == 15 then note(tag .. ' bytes ' .. b, table.concat(row, ' ')) row = {} end
    end
    for _, r in ipairs({ { 0x100, 0x180 }, { 0x300, 0x310 }, { 0x1100, 0x1108 }, { 0x2000, 0x2070 }, { 0x2190, 0x2199 }, { 0x2600, 0x2620 }, { 0x3000, 0x3010 }, { 0xac00, 0xac04 }, { 0xd7ff, 0xe002 }, { 0xfe00, 0xfe10 }, { 0xfff0, 0x10002 }, { 0x1f000, 0x1f010 }, { 0x1f1e6, 0x1f1ea }, { 0x1f600, 0x1f604 }, { 0x10fffe, 0x110002 } }) do
      local row2 = {}
      for c = r[1], r[2] do
        local s = fn.nr2char(c)
        row2[#row2 + 1] = ('%d,%d,%s,%d,%s'):format(fn.strwidth(s), fn.strdisplaywidth(s), show(fn.strtrans(s)), fn.charclass(s), fn.match(s, [[\p]]))
      end
      note(tag .. (' range %x'):format(r[1]), table.concat(row2, ' '))
    end
  end
  for _, name in ipairs(names) do
    local s = texts[name]
    note(tag .. ' ' .. name, fn.strwidth(s), fn.strdisplaywidth(s), fn.strdisplaywidth(s, 3), fn.strtrans(s), fn.charclass(s), api.nvim_strwidth(s), fn.printf('%.5S|%6.3S', s, s), fn.strcharlen(s))
  end
end

local settings = {
  { 'default', '' }, { 'uhex', 'set display=uhex' }, { 'uhex off', 'set display=lastline' }, { 'isprint none', 'set isprint=' }, { 'isprint few', 'set isprint=@,^a-z,160-170,^165,1-3' },
  { 'isprint all', 'set isprint=1-255' }, { 'isprint uhex', 'set display=uhex isprint=128-140,^130' }, { 'isident', 'set isident=a-f,_,192-200' }, { 'isfname', 'set isfname=@,^b,#,1-5' }, { 'iskeyword', 'setlocal iskeyword=@,^c,#,48-50,200-210' },
  { 'lisp', 'setlocal lisp iskeyword=@' }, { 'ambi', 'set ambiwidth=double fillchars= listchars=' }, { 'noemoji', 'set noemoji' }, { 'arabic', 'set arabicshape' }, { 'noarabic', 'set noarabicshape' },
}
local function reset()
  fn.setcellwidths({})
  vim.cmd('set isprint& isident& isfname& display& ambiwidth& emoji& arabicshape& fillchars& listchars& | setlocal iskeyword& lisp&')
end
for _, setting in ipairs(settings) do
  vim.cmd(setting[2])
  widths(setting[1], true)
  reset()
end
for _, bad in ipairs({ 'isprint=1-', 'isprint=256', 'isprint=9-3', 'isident=a-f,300', 'isfname=^', 'isfname=a-z,,b,1--', 'iskeyword=9-3', 'iskeyword=@,', "shada=x", "shada='", "shada='10,:", "shada=\1", 'shada=<\t', 'showbreak=가', 'showbreak=a\tb', 'showbreak=\1', 'showbreak=e\u{301}x', 'showbreak=\u{ff}' }) do
  local name, value = bad:match('^(%w+)=(.*)$')
  local ok, err = pcall(function() vim.o[name] = value end)
  note('set ' .. show(bad), ok, ok and '' or tostring(err):match('E%d+:.*'), vim.o[name])
  widths('after ' .. show(bad), false)
  vim.cmd('set ' .. name .. '&')
  reset()
end
for i, list in ipairs({ { { 0x2500, 0x25ff, 2 } }, { { 0x80, 0x9f, 1 } }, { { 0x100, 0x17f, 2 }, { 0x263a, 0x263a, 1 }, { 0x1f600, 0x1f600, 1 }, { 0xac00, 0xac00, 1 } }, { { 0x41, 0x42, 2 } }, { { 0x200, 0x100, 1 } }, { { 0x100, 0x200, 3 } }, { { 0x100, 0x200, 1 }, { 0x150, 0x300, 2 } } }) do
  try('setcellwidths ' .. i, fn.setcellwidths, list)
  note('getcellwidths', fn.getcellwidths())
  widths('cellwidths ' .. i, i <= 3)
  reset()
end

vim.o.columns, vim.o.lines = 60, 24
local lines = {}
for _, name in ipairs(names) do lines[#lines + 1] = (texts[name]:gsub('\n', '\r')) end
lines[#lines + 1] = '    indented 가나다라마바사 words and\tmore words\u{301} that wrap at the end 😀😀 of a line'
lines[#lines + 1] = '\t\t- item\1\2\3 가\t가\t☺\u{fe0f}\u{ff}\xff end-of-line, with; some: breaks!and more text to wrap'
lines[#lines + 1] = ('가'):rep(40) .. 'x' .. ('é'):rep(10)
lines[#lines + 1] = ('a가\t'):rep(12)
local function positions(tag, step)
  local win = api.nvim_get_current_win()
  for l = 1, #lines do
    api.nvim_win_set_cursor(win, { l, 0 })
    vim.cmd('redraw!')
    local row = {}
    for c = 1, #lines[l] + 1, step do
      local p = fn.screenpos(win, l, c)
      local v = fn.virtcol({ l, c }, 1)
      row[#row + 1] = ('%d-%d@%d,%d-%d'):format(v[1], v[2], p.row, p.col, p.endcol)
    end
    row[#row + 1] = '$' .. fn.virtcol({ l, '$' })
    for _, keys in ipairs({ '5|', '23|', 'g$', 'gM', 'g0', '$', 'gj', 'gk', '$h', 'w', 'E', 'ge' }) do
      vim.cmd('normal! ' .. keys)
      row[#row + 1] = keys .. ':' .. table.concat(fn.getcurpos(), ',', 2, 4) .. '/' .. fn.virtcol('.')
    end
    for _, v in ipairs({ 1, 7, 30, 61 }) do row[#row + 1] = 'v' .. fn.virtcol2col(win, l, v) end
    note(tag .. ' line ' .. l, table.concat(row, ' '))
  end
  for _, top in ipairs({ 1, #names, #lines - 3 }) do
    vim.cmd(('normal! %dGzt'):format(top))
    vim.cmd('redraw!')
    for r = 1, 22 do
      local cells = {}
      for c = 1, vim.o.columns do cells[c] = fn.screenstring(r, c) end
      note(('%s screen %d.%d'):format(tag, top, r), table.concat(cells))
    end
  end
end
vim.cmd('enew!')
api.nvim_buf_set_lines(0, 0, -1, false, lines)
local layouts = {
  { 'plain', '' }, { 'ts3', 'setlocal tabstop=3' }, { 'vts', 'setlocal vartabstop=4,10,3' }, { 'nowrap', 'setlocal nowrap sidescroll=1' }, { 'list', 'setlocal list listchars=tab:<->,eol:$,nbsp:%,trail:-' },
  { 'list notab', 'setlocal list listchars=eol:$' }, { 'list tab two', 'setlocal list vartabstop=5,2 listchars=tab:>-' }, { 'showbreak', 'setlocal showbreak=+가+' }, { 'showbreak ok', 'setlocal showbreak=>é>' }, { 'breakindent', 'setlocal breakindent breakindentopt=shift:2,min:10,sbr showbreak=>>' },
  { 'breakindent list', [[setlocal breakindent breakindentopt=list:-1 formatlistpat=^\\s*[-]\\s*]] }, { 'linebreak', 'setlocal linebreak tabstop=5' }, { 'linebreak vts', 'setlocal linebreak vartabstop=4,9 breakindent number' }, { 'uhex', 'set display=uhex,lastline' },
  { 'isprint', 'set isprint=@,^b,128-255' }, { 'ambi', 'set fillchars= listchars= ambiwidth=double' }, { 'noemoji', 'set noemoji' }, { 'rightleft', 'setlocal rightleft' }, { 'virtualedit', 'set virtualedit=all' }, { 'conceal', 'setlocal conceallevel=2 numberwidth=6 number' }, { 'mac', 'setlocal fileformat=mac' },
}
for _, layout in ipairs(layouts) do
  local ok, err = pcall(vim.cmd, layout[2])
  if not ok then note(layout[1], tostring(err):match('E%d+:.*')) end
  positions(layout[1], layout[1] == 'plain' and 1 or 3)
  vim.cmd('setlocal tabstop& vartabstop& wrap& list& listchars& showbreak& breakindent& breakindentopt& formatlistpat& linebreak& number& numberwidth& rightleft& conceallevel& fileformat& | set sidescroll& virtualedit& listchars&')
  reset()
end
for _, cw in ipairs({ { { 0x2500, 0x25ff, 2 } }, { { 0xac00, 0xd7a3, 1 } } }) do
  fn.setcellwidths(cw)
  positions('cellwidths ' .. cw[1][1], 2)
  reset()
end

-- Edits that count cells.
local function edited(tag, text, keys)
  vim.cmd('enew!')
  api.nvim_buf_set_lines(0, 0, -1, false, text)
  local ok, err = pcall(vim.cmd, 'exe "normal! ' .. keys .. '"')
  note(tag, api.nvim_buf_get_lines(0, 0, -1, false), fn.getcurpos(), fn.getregtype('"'), ok and '' or tostring(err):match('E%d+:.*'))
end
for _, name in ipairs(names) do
  local s = texts[name]:gsub('\n', '\r')
  edited('block ' .. name, { s, 'one', s .. s, '가나다' }, [[gg0\<C-v>3jly$p]])
  edited('block $ ' .. name, { s, 'one two', s .. s, '가나다' }, [[gg0\<C-v>3j$yG$p]])
  edited('block tab ' .. name, { '\ta\tb', s, '\tc' }, [[gg0\<C-v>2jd1Gp]])
  edited('ctrl-w ' .. name, { 'x' .. s .. '한글z' .. s }, [[A\<C-w>\<C-w>\<C-w>]])
  edited('replace ' .. name, { s, s }, [[ggR\<C-k>a:bc\<C-e>\<BS>\<BS>]])
  edited('swap ' .. name, { s }, [[$xPg~~]])
  edited('expandtab ' .. name, { s }, [[A\<C-v>\<Tab>\<Tab>|]])
end
for _, c in ipairs({ { 's1:/*,mb:가,ex:*/', '/* hello' }, { 'sr:/*,mb:*,ex:*/', '/* hello' }, { 'sr:가나,mb:가,ex:/', '가나 hello' }, { 'sr:é\1,mb:\1,ex:/', 'é\1 hello' }, { 's:가가,mb:x,e:/', '  가가\thello' }, { 'sr:\xc3,mb:\xc3,ex:\xc3', '\xc3hello' } }) do
  vim.cmd('enew! | set formatoptions=ro')
  vim.bo.comments = c[1]
  api.nvim_buf_set_lines(0, 0, -1, false, { c[2] })
  vim.cmd('exe "normal! oa\\<CR>b\\<CR>/"')
  note('comment ' .. show(c[1]), api.nvim_buf_get_lines(0, 0, -1, false))
end
vim.cmd('enew! | set formatoptions&')
vim.bo.textwidth = 20
edited('format', { ('가나다 라마바 é😀 '):rep(4) .. '\1\2\3' }, 'gqq')

-- Messages.
for _, name in ipairs(names) do
  local s = texts[name]
  fn.setreg('a', s)
  note('messages ' .. name, fn.execute('echo g:x', 'silent!'), fn.execute('registers a'), pcall(vim.cmd, 'highlight ' .. s:gsub('[%s|"]', '') .. ' gui=bold'))
  api.nvim_buf_set_lines(0, 0, -1, false, { (s:gsub('\n', '\r')) })
  vim.cmd('normal! gg0')
  note('ga ' .. name, fn.execute('ascii'), fn.execute('normal! g8'), fn.execute('list'), fn.execute('set list listchars=tab:>-,eol:$ | print | set list&'))
  vim.cmd('redraw')
  api.nvim_echo({ { s, 'Error' }, { 'x' } }, false, {})
  local cells = {}
  for c = 1, vim.o.columns do cells[c] = fn.screenstring(vim.o.lines, c) end
  note('echo ' .. name, table.concat(cells), fn.screencol())
end
for b = 1, 255 do
  note('regs ' .. b, pcall(vim.cmd, 'normal! "' .. fn.nr2char(b) .. 'p'))
  local ok, err = pcall(vim.cmd, 'highlight a' .. string.char(b) .. 'b gui=bold')
  note('group ' .. b, ok, ok and '' or tostring(err):match('E%d+:.*') or tostring(err))
end
for _, name in ipairs(names) do
  for _, pos in ipairs({ 'left', 'center', 'right' }) do
    local buf = api.nvim_create_buf(false, true)
    local ok, win = pcall(api.nvim_open_win, buf, false, { relative = 'editor', row = 2, col = 2, width = 14, height = 1, border = 'single', title = (texts[name]:gsub('\n', '')), title_pos = pos, footer = { { '가' .. texts[name]:gsub('\n', ''), 'Error' }, { 'z' } }, footer_pos = pos })
    vim.cmd('redraw')
    local cells = {}
    for _, r in ipairs({ 3, 5 }) do for c = 1, 24 do cells[#cells + 1] = fn.screenstring(r, c) end end
    note('title ' .. name .. pos, ok, ok and '' or win, table.concat(cells))
    if ok then api.nvim_win_close(win, true) end
  end
  note('border ' .. name, pcall(api.nvim_open_win, 0, false, { relative = 'editor', row = 2, col = 2, width = 14, height = 1, border = { texts[name] } }))
  vim.cmd('only!')
end
-- Names in files, the environment and the command line.
vim.env.FO_1, vim.env['FO'] = 'val1', 'val2'
for _, isident in ipairs({ '@,48-57,_,192-255', '@', '@,48-57,_,-,.' }) do
  vim.cmd('set isident=' .. isident)
  note('env ' .. isident, fn.expand('$FO_1/x $FO-1 $FO.1'), select(2, pcall(vim.fn.eval, '[$FO_1, $FO]')), fn.getcompletion('echo $FO', 'cmdline'), fn.getcompletion('edit $F', 'cmdline'))
end
reset()
for _, isfname in ipairs({ '', '@,48-57,/,.', '@,#,200-220', '1-255,^x' }) do
  vim.cmd('set isfname=' .. isfname)
  local row = {}
  for _, s in ipairs({ 'see /usr/x.c:12 now', 'a#b,c d', '가/나.txt', 'it{1}\\ x', 'http://a.b/c?d' }) do
    api.nvim_buf_set_lines(0, 0, -1, false, { s })
    for c = 0, #s, 2 do
      api.nvim_win_set_cursor(0, { 1, math.min(c, #s - 1) })
      row[#row + 1] = fn.expand('<cfile>') .. ';' .. fn.expand('<cword>') .. ';' .. fn.expand('<cWORD>')
    end
  end
  note('cfile ' .. isfname, row, fn.glob2regpat('a\\#b{c,d}\\,*'), fn.fnameescape('a b#c%'), fn.shellescape('a\\#!%', 1))
end
reset()
-- Texts that are given back whole: escaped, in another case, without backslashes, with what cannot be printed shown.
local words = { [[a\ b]], [[a\\b\]], [[\*x\?]], "it's", 'a!b %:h # #2 <cword> <cWORD>x <sfile> <none> \\', 'İıſßẞǅﬀé', '\\', '', '  -12x' }
for _, name in ipairs(names) do words[#words + 1] = texts[name] end
for i, word in ipairs(words) do
  local row = {}
  for _, shell in ipairs({ 'sh', 'csh', 'fish' }) do
    vim.o.shell = shell
    vim.list_extend(row, { fn.shellescape(word), fn.shellescape(word, 1), fn.fnamemodify(word, ':S') })
  end
  vim.cmd('set shell&')
  note('texts ' .. i, row, fn.tolower(word), fn.toupper(word), fn.strtrans(word), fn.fnameescape(word), fn.glob(word .. '*'), fn.expand(word))
  try('set ' .. i, vim.cmd, 'set no' .. word:gsub('[|"\n]', '') .. 'such')
  try('args ' .. i, vim.cmd, 'args ' .. word:gsub('[|"\n]', ''))
  note('argv', fn.argv())
  vim.cmd('enew! | setlocal foldmethod=manual')
  api.nvim_buf_set_lines(0, 0, -1, false, { (word:gsub('\n', '\r')), 'x', 'Abc' .. word:gsub('\n', ''), 'abc' })
  vim.cmd('1,2fold')
  vim.wo.foldtext = 'getline(1) .. "\\t\\x01\\x80"'
  note('fold ' .. i, fn.foldtextresult(1))
  vim.cmd('redraw')
  local cells = {}
  for c = 1, 50 do cells[c] = fn.screenstring(1, c) end
  note('fold screen', table.concat(cells))
  vim.o.ignorecase, vim.o.smartcase = true, true
  for _, keys in ipairs({ '/ab\\<C-l>\\<C-l>', '/ab\\<C-g>\\<C-l>', '/\\<C-r>\\<C-w>\\<C-l>' }) do
    vim.o.incsearch = true
    vim.cmd('normal! gg')
    fn.histdel('/')
    pcall(vim.cmd, 'exe "normal! ' .. keys .. '\\<CR>"')
    note('incsearch ' .. keys, fn.histget('/'), fn.getcurpos())
  end
  vim.cmd('set ignorecase& smartcase& incsearch&')
end
for _, name in ipairs({ 'sp ace', 'st*r', 'br[a', [[ba\ck]], 'pl' }) do fn.writefile({}, name) end
for _, pattern in ipairs({ [[sp\ a*]], [[st\*r]], [[st\*?]], [[br\[*]], [[ba\\*]], [[p\l]], [[sp\ ace]], [[*\ *]], [[./sp\ ace]] }) do
  note('glob ' .. pattern, fn.glob(pattern), fn.getcompletion('edit ' .. pattern, 'cmdline'), fn.getcompletion(pattern, 'file'))
end
api.nvim_buf_set_lines(0, 0, -1, false, { 'wörter Wörter wort 가나다 가나 naïve x#y' })
for _, keys in ipairs({ 'w', '가', 'x', 'n', 'W' }) do
  vim.cmd('exe "normal! o' .. keys .. '\\<C-n>\\<Esc>"')
  note('complete ' .. keys, fn.getline('.'))
end
-- 'iskeyword' fills the global table again only when it would be another one.
local function classes()
  local row = {}
  for b = 1, 255 do
    local s = fn.nr2char(b)
    row[#row + 1] = ('%d%d%d%d%d'):format(fn.strwidth(s), fn.match(s, [[\i]]) + 1, fn.match(s, [[\k]]) + 1, fn.match(s, [[\f]]) + 1, fn.match(s, [[\p]]) + 1)
  end
  return table.concat(row, ' ')
end
for i, command in ipairs({
  'setlocal iskeyword=@,48-57', 'set isident=@,_', 'setlocal iskeyword+=-', 'set isident=1-,x', 'setlocal iskeyword=@',
  'set isfname=a-z,@-@', 'setlocal iskeyword=1-', 'setlocal iskeyword=48-57', 'set isprint=', 'setlocal iskeyword=_', 'set isprint=@,1-300',
  'setlocal iskeyword=@,^a-z', 'set display=uhex', 'setlocal iskeyword=@', 'set display=', 'setlocal iskeyword=a', 'set casemap=',
  'setlocal iskeyword=@,192-255', 'set isident=@', 'set casemap&', 'setlocal iskeyword=@', 'set lisp', 'setlocal iskeyword=@', 'set nolisp',
  'new | setlocal iskeyword=x', 'quit', 'set isident& isfname& isprint& iskeyword&',
}) do
  try('table ' .. i .. ' ' .. command, vim.cmd, command)
  note('table ' .. i, classes(), vim.bo.iskeyword, vim.o.isident, vim.o.isprint, vim.o.isfname)
end
try('lambda', vim.cmd, 'function <lambda>12x()')
try('lambda 2', vim.cmd, 'function <lambda>')
note('done', #out)
local file = assert(io.open(vim.g.result, 'w'))
file:write(table.concat(out, '\n'))
file:close()
vim.cmd('qa!')
"""


def rows(binary: Path, directory: Path, tag: str) -> list[str]:
    home = directory / tag
    home.mkdir()
    script, result = home / "probe.lua", home / "rows"
    script.write_text(PROBE)
    run = subprocess.run(
        [binary, "--clean", "--headless", "--cmd", f"let g:result = '{result}'", "-S", script, "-c", "qa!"],
        cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL, capture_output=True, timeout=170, check=False,
    )
    if not result.exists():
        raise SystemExit(f"FAIL: {tag} wrote no rows: {run.returncode} {run.stderr[-900:]!r}")
    return result.read_text(errors="surrogateescape").replace(str(home), "HOME").split("\n")


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="character-width-") as directory:
        expected = rows(ORACLE, Path(directory), "nvim")
        actual = rows(binary, Path(directory), "rvi")
    different = [(a, b) for a, b in zip(expected, actual) if a != b]
    for want, got in different[:12]:
        at = next((i for i, (x, y) in enumerate(zip(want, got)) if x != y), min(len(want), len(got)))
        start = max(0, at - 60)
        print(f"{want[:40]!r} at {at}\n  nvim {want[start:at + 100]!r}\n  rvi  {got[start:at + 100]!r}")
    if different or len(expected) != len(actual):
        print(f"FAIL: {len(different)} of {len(expected)} rows differ ({len(actual)} rows from rvi)")
        return 1
    print(f"character width table parity: PASS ({len(expected)} rows)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
