-- Completion of `:set {option}=` values. 'fileformats' and 'viewoptions' have
-- no value list of their own: the C editor completes them from the lists of
-- 'fileformat' and 'sessionoptions'. Every result must match C.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local names = {'fileformats', 'ffs', 'viewoptions', 'vop', 'fileformat', 'ff', 'sessionoptions', 'ssop', 'backspace', 'virtualedit'}
local tails = {'=', '+=', '^=', '-=', ':', '=u', '=d', '=f', '=c', '+=m', '+=b', '-=u', '-=f', '=unix,', '=unix,d', '=folds,', '=folds,c',
  '+=unix,', '=x', '=,', '=unix,dos,mac,', '=é', '&', '<', '?'}
for _, name in ipairs(names) do
  for _, tail in ipairs(tails) do
    for _, command in ipairs({'set', 'setlocal', 'setglobal'}) do
      record(command .. ' ' .. name .. tail, function()
        vim.cmd('set ffs& vop& ff& ssop& bs& ve&')
        return vim.fn.getcompletion(command .. ' ' .. name .. tail, 'cmdline')
      end)
    end
  end
end
for _, value in ipairs({'', 'mac', 'unix', 'dos,unix,mac', 'folds', 'options,folds,cursor,curdir,slash,unix'}) do
  for _, name in ipairs({'ffs', 'vop'}) do
    record(name .. ' set to ' .. value, function()
      vim.cmd('set ffs& vop&')
      local out = {pcall(vim.cmd, 'set ' .. name .. '=' .. value)}
      for _, tail in ipairs({'=', '+=', '-=', '^=', '=m', '+=o'}) do
        out[#out + 1] = vim.fn.getcompletion('set ' .. name .. tail, 'cmdline')
      end
      vim.cmd('set ffs& vop&')
      return out
    end)
  end
end
record('typed with wildchar', function()
  local out = {}
  for _, keys in ipairs({':set ffs=\1\2"\r', ':set vop+=\1\2"\r', ':set ffs=m\t\2"\r', ':set vop=fo\t\2"\r'}) do
    vim.api.nvim_feedkeys(keys, 'tx', false)
    out[#out + 1] = vim.fn.histget(':', -1)
  end
  return out
end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
