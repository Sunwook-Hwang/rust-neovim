-- The 'breakindent' cache compares the cached line and 'formatlistpat' with strcmp() (perf round 7).
-- Draw wrapped lines whose cache must hit or miss: identical lines, lines that are prefixes of each
-- other, lines differing only in the first or last byte or after a long common prefix, multibyte and tab
-- indents, edited lines, another buffer with the same text, 'formatlistpat' changes with
-- 'breakindentopt' list:N and list:-1, 'list' with and without a tab in 'listchars', and showbreak.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local api = vim.api
vim.o.columns = 50
vim.o.lines = 30
local function screen()
  vim.cmd('redraw!')
  local rows = {}
  for r = 1, vim.o.lines - 1 do
    local s = {}
    for c = 1, vim.o.columns do s[#s + 1] = vim.fn.screenstring(r, c) end
    rows[r] = table.concat(s)
  end
  return rows
end
local function heights()
  local out = {}
  for l = 1, api.nvim_buf_line_count(0) do
    out[l] = api.nvim_win_text_height(0, {start_row = l - 1, end_row = l - 1}).all
  end
  return out
end
local long = ('word '):rep(40)
local base = {
  '    ' .. long,
  '    ' .. long,
  '    ' .. long .. 'x',
  '    ' .. long .. 'y',
  '\t' .. long,
  '  \t ' .. long,
  '\t  ' .. long,
  '   ' .. long,
  '      ' .. long:sub(1, 120),
  '      ' .. long:sub(1, 121),
  '',
  '1. ' .. long,
  '  12) ' .. long,
  '  - ' .. long,
  '　　日本語 ' .. ('日本語 '):rep(30),
  '\t\t' .. ('é '):rep(80),
  ('a'):rep(400),
  ('a'):rep(399) .. 'b',
}
local function setup()
  vim.cmd('enew!')
  api.nvim_buf_set_lines(0, 0, -1, false, base)
  vim.wo.wrap = true
  vim.wo.breakindent = true
  vim.wo.list = false
  vim.o.showbreak = ''
  vim.wo.breakindentopt = ''
  vim.bo.tabstop = 8
end
for _, opt in ipairs({'', 'shift:2', 'min:30', 'sbr', 'list:3', 'list:-1', 'column:10', 'shift:-3,list:2'}) do
  record('briopt ' .. opt, function()
    setup()
    vim.wo.breakindentopt = opt
    if opt:find('sbr') then vim.o.showbreak = '>>' end
    local out = {screen(), heights()}
    vim.cmd('normal! 5G')
    out[#out + 1] = screen()
    return out
  end)
end
record('edit keeps text, tick changes', function()
  setup()
  local a = screen()
  api.nvim_buf_set_lines(0, 1, 2, false, {'    ' .. long})
  local b = screen()
  api.nvim_buf_set_lines(0, 1, 2, false, {'        ' .. long})
  return {a, b, screen(), heights()}
end)
record('tabstop and list', function()
  setup()
  local out = {}
  for _, ts in ipairs({8, 4, 2}) do
    vim.bo.tabstop = ts
    out[#out + 1] = screen()
  end
  vim.wo.list = true
  vim.o.listchars = 'eol:$'
  out[#out + 1] = screen()
  vim.o.listchars = 'tab:> ,eol:$'
  out[#out + 1] = screen()
  vim.wo.list = false
  return out
end)
record('formatlistpat changes', function()
  setup()
  vim.wo.breakindentopt = 'list:-1'
  local out = {screen()}
  vim.bo.formatlistpat = [[^\s*\d\+[.)]\s*]]
  out[#out + 1] = screen()
  vim.bo.formatlistpat = [[^\s*\d\+[.)]\s\+]]
  out[#out + 1] = screen()
  vim.bo.formatlistpat = [[^\s*-\s\+]]
  out[#out + 1] = screen()
  return out
end)
record('two buffers same text', function()
  setup()
  local first = api.nvim_get_current_buf()
  vim.cmd('vsplit | enew')
  api.nvim_buf_set_lines(0, 0, -1, false, base)
  vim.wo.breakindent = true
  vim.bo.tabstop = 4
  local out = {screen()}
  api.nvim_set_current_buf(first)
  out[#out + 1] = screen()
  vim.cmd('only')
  return out
end)
record('cursor motions over wrapped rows', function()
  setup()
  local out = {}
  for _, k in ipairs({'gg', '3gj', '7gj', '$', 'g0', '12gj', 'G', 'gk', '2gk'}) do
    vim.cmd('normal! ' .. k)
    out[#out + 1] = {vim.fn.line('.'), vim.fn.col('.'), vim.fn.virtcol('.'), vim.fn.winline(), vim.fn.wincol()}
  end
  return out
end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
