local results = {}
local function record(v) results[#results + 1] = v end
local function command(cmd) return vim.api.nvim_exec2(cmd, {output = true}).output end
local function version(cmd)
  return command(cmd):gsub('NVIM v[^\n]+','NVIM <build>'):gsub('Compilation: [^\n]+','Compilation: <flags>')
end
record(version('version'))
record(version('verbose version'))
record(command('version 9.99'))
for _, w in ipairs({12, 24, 80}) do
  vim.o.columns = w
  vim.cmd('args a ab abc defg é 長い abcdefghijklmnopqrst')
  record(command('args'))
  vim.cmd('argument 3')
  record(command('args'))
end

local ffi = require('ffi')
ffi.cdef[[void list_in_columns(char **items, int size, int current);]]
local column_items = ffi.new('char *[4]')
local words = {'long name', '', 'wide 界'}
for i, word in ipairs(words) do column_items[i-1] = ffi.cast('char *', word) end
_G.version_columns = function(size) ffi.C.list_in_columns(column_items, size, 2) end
for _, size in ipairs({0, 3, -1}) do
  record(command('lua version_columns(' .. size .. ')'))
end
_G.version_columns = nil

package.path = vim.fs.dirname(vim.env.VIMRUNTIME) .. '/?.lua;' .. package.path
local session = require('test.client.session').new(require('test.client.uv_stream').ProcStream.spawn(
  {vim.v.progpath, '--embed', '-n', '-u', 'NONE', '-i', 'NONE'}))
local function call(method, ...)
  local ok, result = session:request(method, ...)
  assert(ok, vim.inspect(result))
  return result
end
call('nvim_ui_attach', 80, 26, {ext_linegrid = true})
local capture = [=[
local ffi = require('ffi')
if not rawget(_G, 'intro_probe_ready') then
  ffi.cdef[[bool may_show_intro(void); void intro_message(bool);]]
  _G.intro_probe_ready = true
end
local colon = ...
ffi.C.intro_message(colon)
local rows = {}
for r = 1, vim.o.lines do
  local cells = {}
  for c = 1, vim.o.columns do
    cells[#cells + 1] = vim.fn.screenstring(r, c) .. '/' .. vim.fn.screenattr(r, c)
  end
  rows[r] = vim.fn.sha256(table.concat(cells, ','))
end
return {ffi.C.may_show_intro(), rows}
]=]
for _, size in ipairs({{80,26},{49,26},{50,20},{80,8}}) do
  call('nvim_ui_try_resize', size[1], size[2])
  for _, colon in ipairs({false,true}) do
    call('nvim_command', 'redraw!')
    record(call('nvim_exec_lua', capture, {colon}))
  end
end
for _, setup in ipairs({'set shortmess+=I', 'set shortmess-=I', 'split', 'only', 'file named', 'call setline(1, "text")'}) do
  call('nvim_command', setup)
  record(call('nvim_exec_lua', 'return require("ffi").C.may_show_intro()', {}))
end
call('nvim_input', ':intro<CR> :let g:intro_probe_done = 1<CR>')
local completed = vim.wait(3000, function()
  return call('nvim_eval', 'get(g:, "intro_probe_done", 0)') == 1
end)
session:close('term')
assert(completed, ':intro did not return to normal commands')
record(completed)
vim.fn.writefile({vim.json.encode(results)}, assert(vim.env.REOVIM_REPORT))
