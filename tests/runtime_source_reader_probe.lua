local reports = {}
local function capture(label, action)
  vim.g.reader_values = {}
  local ok, err = pcall(action)
  reports[#reports + 1] = {label, ok, ok and '' or tostring(err):match('E%d+'), vim.g.reader_values}
end
local function source(name, bytes)
  local file = assert(io.open(name, 'wb'))
  assert(file:write(bytes))
  assert(file:close())
  vim.cmd.source(vim.fn.fnameescape(name))
end

for _, sep in ipairs({'\n', '\r\n'}) do
  for _, tail in ipairs({'', sep}) do
    capture('BOM ' .. (sep == '\n' and 'LF' or 'CRLF') .. ' tail ' .. #tail, function()
      source('reader.vim', '\239\187\191call add(g:reader_values,"first")' .. sep
        .. 'call add(g:reader_values,expand("<slnum>"))' .. tail)
      assert(vim.deep_equal(vim.g.reader_values, {'first', '2'}))
    end)
  end
end
capture('source encoding changes between physical lines', function()
  source('latin.vim', 'scriptencoding latin1\ncall add(g:reader_values,"caf\233")\n'
    .. 'scriptencoding utf-8\ncall add(g:reader_values,"한글")')
  assert(vim.deep_equal(vim.g.reader_values, {'café', '한글'}))
end)
capture('mixed file separators', function()
  source('mixed.vim', 'call add(g:reader_values,1)\r\ncall add(g:reader_values,2)\n'
    .. 'call add(g:reader_values,3)\r\n')
end)
local continued = {'let g:reader_text = "0"', '  \\ . "1"', '  "\\ ignored comment',
                   '\t\\ . "2"', 'call add(g:reader_values, g:reader_text)',
                   'call add(g:reader_values, expand("<slnum>"))'}
for _, mode in ipairs({'file', 'buffer', 'string'}) do
  capture(mode .. ' source with lookahead', function()
    if mode == 'file' then source('joined.vim', table.concat(continued, '\n'))
    elseif mode == 'buffer' then
      vim.cmd.enew({bang=true})
      vim.api.nvim_buf_set_lines(0, 0, -1, false, continued)
      vim.cmd.source()
    else vim.api.nvim_exec2(table.concat(continued, '\n'), {}) end
    assert(vim.g.reader_values[1] == '012')
  end)
end
capture('cpoptions C disables joining', function()
  vim.opt.cpoptions:append('C')
  local ok, error = pcall(source, 'nojoin.vim', table.concat(continued, '\n'))
  vim.opt.cpoptions:remove('C')
  if not ok then error = tostring(error):match('E%d+') end
  vim.g.reader_values = {ok, error or ''}
end)
capture('debug tick changes between lines', function()
  source('breaks.vim', 'breakadd file 99 *breaks.vim\n'
    .. 'call add(g:reader_values, len(split(execute("breaklist"), "\\n")))\n'
    .. 'breakdel *\ncall add(g:reader_values, expand("<slnum>"))')
  assert(vim.g.reader_values[2] == '4')
end)
capture('profile records continued source lines', function()
  vim.cmd('profile start reader.profile')
  vim.cmd('profile file *profiled.vim')
  source('profiled.vim', table.concat(continued, '\n'))
  vim.cmd('profile stop')
  local profile = table.concat(vim.fn.readfile('reader.profile'), '\n')
  assert(profile:find('profiled.vim', 1, true))
  for _, line in ipairs({continued[1], continued[5], continued[6]}) do
    assert(profile:find(line, 1, true))
  end
end)
for _, row in ipairs(reports) do
  assert(row[2] or ((row[1]:find('CRLF', 1, true) or row[1] == 'mixed file separators') and row[3] == 'E488'), vim.inspect(row))
end
vim.fn.writefile({vim.json.encode(reports)}, assert(vim.env.REOVIM_REPORT))
