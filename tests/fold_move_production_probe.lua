-- :move must move manual folds in every window of the current tab, including
-- windows opened after the tab was entered (regression: Test_move_folds_around_manual).
local report = {}
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local function folds()
  local closed, level = {}, {}
  for l = 1, vim.fn.line('$') do closed[l] = vim.fn.foldclosed(l); level[l] = vim.fn.foldlevel(l) end
  return {closed, level, vim.api.nvim_buf_get_lines(0, 0, -1, false)}
end
local lines = {}
for _, x in ipairs({'a', 'b', 'c'}) do
  lines[#lines + 1] = x
  for _ = 1, 5 do lines[#lines + 1] = '\t' .. x end
end
local setups = {new = 'new', same = 'enew', vsplit = 'vnew', tab = 'tabnew', ['tab+new'] = 'tabnew | new', ['split view'] = 'enew | split'}
local moves = {'7,12m0', '10,12m0', '1,3m$', '2,6m12', '8,12m1', '3,4m10', '14,18m0', '1m$', '13m0', '5,9m15', '7,12m0 | 10,12m0'}
for name, setup in pairs(setups) do
  for _, mv in ipairs(moves) do
    for _, open in ipairs({false, true}) do
      local ok, value = pcall(function()
        vim.cmd('silent! tabonly! | silent! only! | silent! %bwipeout!')
        vim.cmd(setup)
        vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
        vim.cmd('set foldenable foldlevel=0 fdm=indent | redraw! | set fdm=manual')
        if open then vim.cmd('%foldopen') end
        vim.cmd('silent ' .. mv)
        local result = {folds()}
        vim.cmd('normal! zM')
        result[2] = folds()
        if vim.fn.winnr('$') > 1 then vim.cmd('wincmd w'); result[3] = folds() end
        return result
      end)
      report[#report + 1] = {('%s / %s / open=%s'):format(name, mv, tostring(open)), hex(vim.inspect({ok, value}))}
    end
  end
end
table.sort(report, function(a, b) return a[1] < b[1] end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
