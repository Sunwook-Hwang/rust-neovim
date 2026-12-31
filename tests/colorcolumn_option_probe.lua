-- 'colorcolumn' through the real editor: accepted values, rejected values, the
-- value kept after an error, and local versus global setting must match C.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local values = {'', '80', '80,100', '+1', '-1', '+1,-2,80', '0', '256', '257', '80,', ',80', '80,,100', '!bad', 'abc',
  '+', '-', '+0', '1,2,3,4,5,6,7,8,9,10', '80,80,80', '100,80', '+1,+1', '99999', '-99999', ' 80', '80 ', '+a', '8a'}
for _, scope in ipairs({'set', 'setlocal', 'setglobal'}) do
  for _, value in ipairs(values) do
    record(scope .. ' cc=' .. value, function()
      vim.cmd('silent! only! | enew! | set cc& tw=0')
      vim.cmd('setlocal tw=70 | vsplit')
      local result = {pcall(vim.api.nvim_exec2, scope .. ' cc=' .. vim.fn.escape(value, ' '), {output = true})}
      local out = {result, vim.wo.cc, vim.go.cc}
      vim.cmd('wincmd w'); out[#out + 1] = vim.wo.cc
      vim.cmd('new'); out[#out + 1] = vim.wo.cc
      return out
    end)
  end
end
record('append and remove', function()
  vim.cmd('silent! only! | enew! | set cc=80')
  local out = {}
  for _, command in ipairs({'set cc+=100', 'set cc-=80', 'set cc^=+2', 'set cc+=!x', 'set cc<', 'setlocal cc=', 'set cc&'}) do
    out[#out + 1] = {pcall(vim.cmd, command)}; out[#out + 1] = {vim.wo.cc, vim.go.cc}
  end
  return out
end)
record('api', function()
  return {pcall(vim.api.nvim_set_option_value, 'cc', '!bad', {}), pcall(vim.api.nvim_set_option_value, 'cc', '+3', {win = 0}),
          vim.wo.cc, pcall(vim.api.nvim_set_option_value, 'cc', 5, {}), pcall(vim.fn.setwinvar, 0, '&cc', 'x,y'), vim.wo.cc}
end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
