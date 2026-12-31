-- Observe the view in each window after real scroll commands and an explicit :syncbind.
local result = {}
local function view(win)
  return vim.api.nvim_win_call(win, function()
    local v = vim.fn.winsaveview()
    return {v.topline, v.topfill, v.leftcol, v.lnum, v.col}
  end)
end
local function snapshot(label, a, b)
  vim.cmd('redraw!')
  result[#result + 1] = {label, view(a), view(b)}
  return result[#result]
end
for _, opt in ipairs({'ver,jump', 'hor', 'ver,hor,jump'}) do
  vim.cmd('only! | enew! | set nowrap scrolloff=0 sidescrolloff=0')
  vim.o.scrollopt = opt
  local a = vim.api.nvim_get_current_win()
  local lines = {}
  for i = 1, 100 do lines[i] = string.format('%03d ', i) .. string.rep('abcdefgh', 30) end
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.cmd('setlocal scrollbind | vsplit | setlocal scrollbind')
  local b = vim.api.nvim_get_current_win()
  vim.api.nvim_set_current_win(a)
  snapshot(opt .. ' initial', a, b)
  vim.cmd('normal! 12' .. vim.keycode('<C-e>'))
  local moved = snapshot(opt .. ' vertical', a, b)
  assert(moved[2][1] > 1)
  assert((moved[3][1] > 1) == (opt:find('ver', 1, true) ~= nil))
  vim.cmd('normal! 15zl')
  local horizontal = snapshot(opt .. ' horizontal', a, b)
  assert(horizontal[2][3] > 0)
  assert((horizontal[3][3] > 0) == (opt:find('hor', 1, true) ~= nil))
  vim.api.nvim_set_current_win(b)
  vim.cmd('normal! Gzb')
  snapshot(opt .. ' bottom', a, b)
  vim.cmd('syncbind')
  snapshot(opt .. ' syncbind', a, b)
  vim.cmd('setlocal noscrollbind | normal! ggzt')
  snapshot(opt .. ' unbound', a, b)
  vim.cmd('setlocal scrollbind | normal! 3' .. vim.keycode('<C-e>'))
  snapshot(opt .. ' rebound', a, b)
end
vim.cmd('only! | enew! | set scrollopt=ver,jump')
local a = vim.api.nvim_get_current_win()
local lines = {}
for i = 1, 100 do lines[i] = string.format('line %03d', i) end
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
vim.cmd('diffthis | vnew')
local b = vim.api.nvim_get_current_win()
local other = vim.deepcopy(lines)
for i = 1, 8 do table.insert(other, 12, 'extra ' .. i) end
vim.api.nvim_buf_set_lines(0, 0, -1, false, other)
vim.cmd('diffthis | diffupdate | windo setlocal nofoldenable | normal! 30Gzt')
local diff = snapshot('diff filler', a, b)
assert(diff[2][1] > 1 and diff[3][1] > 1)
vim.fn.writefile({vim.json.encode(result)}, assert(vim.env.REOVIM_REPORT))
vim.cmd('qa!')
