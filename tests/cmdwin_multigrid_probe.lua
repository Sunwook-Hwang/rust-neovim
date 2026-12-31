local src = vim.fs.dirname(vim.fs.dirname(debug.getinfo(1, 'S').source:sub(2))) .. '/upstream/neovim'
local build = vim.fs.dirname(vim.fs.dirname(os.getenv('NVIM_PRG')))
package.path = src .. '/?.lua;' .. build .. '/?.lua;' .. package.path
local n = require('test.functional.testnvim')()
local Screen = require('test.functional.ui.screen')
local rows = {}

for _, kind in ipairs({':', '/', '?'}) do
  n.clear()
  n.api.nvim_ui_attach(40, 12, {ext_linegrid = true})
  n.api.nvim_buf_set_lines(0, 0, -1, false, {'first', 'needle', 'last'})
  n.feed('q' .. kind)
  assert(n.fn.getcmdwintype() == kind)
  local line = kind == ':' and 'let g:cmdwin_result = 42' or 'needle'
  n.feed('i' .. line .. '<Esc>')
  assert(n.api.nvim_get_current_line() == line)
  n.feed('<CR>')
  assert(n.fn.getcmdwintype() == '')
  local result = kind == ':' and n.eval('g:cmdwin_result') or n.fn.getreg('/')
  assert(result == (kind == ':' and 42 or 'needle'))
  rows[#rows + 1] = {kind, line, result}
  n.get_session():close()
end

n.clear()
local screen = Screen.new(50, 12, {ext_multigrid = true})
n.exec_lua([[
  vim.o.laststatus = 0
  vim.o.showmode = false
  local lines = {}
  for i = 1, 20 do lines[i] = 'line ' .. i end
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.api.nvim_buf_set_extmark(0, vim.api.nvim_create_namespace('widgets'), 1, 0,
    {virt_lines = {{{'virtual row', 'Normal'}}}})
  vim.cmd('vsplit')
  vim.api.nvim_win_set_cursor(0, {2, 0})
]])
local function snapshot(label)
  n.command('redraw!')
  screen:sleep(80)
  local grid = screen:get_snapshot().grid
  assert(grid:find('## grid') and grid:find('line'), grid)
  rows[#rows + 1] = {label, grid}
  return grid
end
assert(snapshot('split'):find('virtual row', 1, true))
screen:try_resize(20, 5)
snapshot('resize')
n.feed('<C-W>J')
snapshot('move split')
n.feed('zt')
snapshot('scroll')
n.get_session():close()
local file = assert(io.open(os.getenv('REOVIM_REPORT'), 'w'))
file:write(vim.json.encode(rows))
file:close()
os.exit(0)
