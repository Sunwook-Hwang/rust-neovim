-- Word, sentence, paragraph and section motions from many start positions.
local report = {}
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, hex(vim.inspect({ok, value}))}
end
local text = {
  'Hello world.  This is a test!  Is it? Yes (it is.)  "Quoted." Next one. End',
  'foo_bar baz-qux  x.y,z   trailing   ',
  '',
  '   leading blanks and\ttabs\there. One space. Two.  A',
  'short.',
  '',
  '',
  '.SH Section macro',
  'text after macro. More text.) ] Still same?"  New sentence',
  '.PP',
  'paragraph macro above. 日本語の文。次の文です。 mixed ａｂｃ　全角 text',
  '{',
  '  inside braces; a.b(c) -> d::e',
  '}',
  '\fformfeed line',
  'héllo wörld… ça va? naïve—dash  ünïcödé.  Ωmega',
  '.bp',
  'x',
  'last line without period',
}
local starts = {{1, 1}, {1, 7}, {1, 13}, {1, 40}, {1, 75}, {2, 1}, {2, 9}, {2, 34}, {3, 1}, {4, 1}, {4, 12}, {5, 6}, {6, 1}, {7, 1}, {8, 1}, {9, 5}, {9, 29},
                {10, 1}, {11, 24}, {11, 40}, {12, 1}, {13, 10}, {14, 1}, {15, 1}, {16, 6}, {16, 30}, {17, 1}, {18, 1}, {19, 1}, {19, 24}}
local function fresh()
  vim.cmd('silent! %bwipeout!'); vim.cmd('enew')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, text)
end
local function sweep(tag, motions, setup)
  for _, m in ipairs(motions) do
    record(tag .. m, function()
      local out = {}
      for _, st in ipairs(starts) do
        fresh(); if setup then setup() end
        vim.fn.cursor(st[1], st[2])
        vim.v.errmsg = ''
        local ok = pcall(vim.cmd, 'silent! normal! ' .. vim.api.nvim_replace_termcodes(m, true, true, true))
        local p = vim.fn.getcurpos()
        out[#out + 1] = ('%d,%d>%d,%d,%d %s%s%s'):format(st[1], st[2], p[2], p[3], p[4], ok and '' or 'E', vim.v.errmsg ~= '' and '!' or '',
          vim.fn.line('$') ~= #text and (' n=' .. vim.fn.line('$') .. ' ' .. vim.fn.getline('.')) or (vim.fn.getline(p[2]) ~= text[p[2]] and (' ' .. vim.fn.getline('.')) or ''))
      end
      return out
    end)
  end
end
local moves = {'w', 'W', 'b', 'B', 'e', 'E', 'ge', 'gE', '3w', '3W', '2b', '2B', '4e', '2E', '3ge', '2gE', '99w', '99b', '99e', '99ge',
               ')', '(', '2)', '3(', '9)', '9(', '}', '{', '2}', '2{', '9}', '9{', ']]', '[[', '][', '[]', '2]]', '2[[', '][][',
               'dw', 'dW', 'db', 'dB', 'de', 'dE', 'dge', 'cwX<Esc>', 'cWX<Esc>', 'd2w', 'd3e', 'yw', 'd)', 'd(', 'd}', 'd{', 'y}', 'c)X<Esc>', 'd]]', 'd[[',
               'vwd', 'vey', 'v)d', 'v}d', 'v(o)d', 'vbd', 'vged',
               'diw', 'daw', 'diW', 'daW', 'dis', 'das', 'dip', 'dap', 'd2aw', 'd3iw', 'd2as', 'd2is', 'd2ap', 'viwawd', 'visasd', 'vipapd', 'vasd', 'v2isd', 'vlisd', 'vhasd'}
sweep('', moves)
sweep('cpo+=J ', {')', '(', '3)', '2(', 'd)', 'das', 'dis', 'vasasd'}, function() vim.o.cpoptions = vim.o.cpoptions .. 'J' end)
vim.cmd('set cpoptions&')
sweep('sections/para ', {'}', '{', ']]', '[[', '][', '[]', ')', '(', 'dap', 'd}', '3}'}, function() vim.o.sections = 'SHNHH HUnhsh'; vim.o.paragraphs = 'IPLPPPQPP TPipppbp' end)
sweep('empty macros ', {'}', '{', ']]', '[[', ')', '('}, function() vim.o.sections = ''; vim.o.paragraphs = '' end)
sweep('odd macros ', {'}', '{', ']]', '[[', ')', '('}, function() vim.o.sections = 'S b'; vim.o.paragraphs = 'P  x' end)
vim.cmd('set sections& paragraphs&')
sweep('folded ', {'w', 'b', 'e', 'ge', 'W', 'B', 'E', '}', '{', ')', '(', '3w', '3b', '2e', 'dw', 'd}', 'zjw'}, function() vim.cmd('1,2fold | 8,11fold | 16,19fold'); vim.cmd('normal! zM') end)
sweep('ve=all ', {'w', 'b', 'e', 'ge', '5lw', '$5lb', '$3le', '$3lge'}, function() vim.o.virtualedit = 'all' end)
vim.o.virtualedit = ''
sweep('sel=exclusive ', {'ve', 'vee', 'vE', 'v3e', 'vey', 'veed', 'vwed', 'vbed', 'viwed'}, function() vim.o.selection = 'exclusive' end)
sweep('sel=old ', {'ve', 'vwd', 'veed'}, function() vim.o.selection = 'old' end)
vim.o.selection = 'inclusive'
sweep('iskeyword ', {'w', 'b', 'e', 'ge', 'dw', 'diw'}, function() vim.bo.iskeyword = '@,48-57,-,.' end)
sweep('scroll ', {'b', 'ge', '3b', '9ge'}, function() vim.wo.wrap = true; vim.o.lines = 6; vim.o.columns = 20; vim.wo.smoothscroll = true; vim.cmd('normal! G$') end)
vim.o.lines = 24; vim.o.columns = 80

local visual = {'viwiwd', 'vawawd', 'v2awd', 'v3iwd', 'vhhiwd', 'vhhawd', 'vhh2iwd', 'vhh2awd', 'vhhisd', 'vhhasd', 'vhh2asd', 'v)isd', 'v)asd', 'v(isd', 'v(asd',
                'Viwd', 'Vawd', 'Visd', 'Vasd', 'viWaWd', 'vhhaWd', 'visisd', 'vasasasd', 'v3asd', 'vjisd', 'vkasd', 'viwy', 'vasy'}
sweep('visual ', visual)
sweep('visual sel=exclusive ', visual, function() vim.o.selection = 'exclusive' end)
vim.o.selection = 'inclusive'
-- Single-line and edge buffers.
for _, b in ipairs({{''}, {'a'}, {' '}, {'a.'}, {'.'}, {'a. b'}, {'', '', ''}, {'x', '', 'y'}, {'.SH', '.SH'}, {'}', '}'}, {'a.  ', '  ', 'b'}, {'one two', ''}, {'', 'one.', ''}}) do
  record('edge ' .. vim.inspect(b), function()
    local out = {}
    for _, m in ipairs({'w', 'b', 'e', 'ge', ')', '(', '}', '{', ']]', '[[', 'dw', 'de', 'd)', 'd}', 'daw', 'das', 'dap', 'diw', 'dis', 'dip', 'G$w', 'G$e', 'G$)', 'G$}', 'Gdap', 'G$das'}) do
      vim.cmd('silent! %bwipeout!'); vim.cmd('enew'); vim.api.nvim_buf_set_lines(0, 0, -1, false, b)
      vim.v.errmsg = ''
      pcall(vim.cmd, 'silent! normal! ' .. m)
      local p = vim.fn.getcurpos()
      out[#out + 1] = ('%s>%d,%d %s|%s'):format(m, p[2], p[3], vim.v.errmsg ~= '' and '!' or '', table.concat(vim.api.nvim_buf_get_lines(0, 0, -1, false), '\\n'))
    end
    return out
  end)
end
record('jumplist after ) }', function()
  fresh(); vim.cmd('clearjumps'); vim.cmd('normal! gg)))}}((')
  local out = {}
  for _, j in ipairs(vim.fn.getjumplist()[1]) do out[#out + 1] = j.lnum .. ':' .. j.col end
  return out
end)

vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
