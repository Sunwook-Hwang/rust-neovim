-- 'helplang' through the real editor: which values are accepted, the error for
-- the rejected ones and the value kept afterwards must match C. The C check
-- walks the value three bytes at a time, so a comma may stand inside an item.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local values = {'', 'ab', 'ab,cd', 'ab,cd,ef', 'en,de', 'EN', 'a', 'abc', 'ab,', ',ab', 'ab,c', 'ab,cde', 'ab;cd', 'abcd',
  ',', ',,', ',,,', ',,,,', ',,,,,', 'a,', ',a', 'a,,', ',a,', 'ab,,,', 'ab,,,,cd', ',,,ab', 'a,,b,', 'a,,,b', ',,,a,',
  'é', 'éa', 'ab,é', 'é,ab', 'é,', 'ab, ', '  ', ' ,'}
for _, operator in ipairs({'=', '+=', '^=', '-='}) do
  for _, value in ipairs(values) do
    record('set hlg' .. operator .. value, function()
      vim.cmd('set hlg=xy')
      return {pcall(vim.api.nvim_exec2, 'set hlg' .. operator .. vim.fn.escape(value, ' '), {output = true}), vim.o.hlg}
    end)
  end
end
for _, value in ipairs(values) do
  record('other ways ' .. value, function()
    vim.cmd('set hlg=xy')
    vim.g.probe_value = value
    local out = {pcall(vim.api.nvim_set_option_value, 'helplang', value, {}), vim.o.hlg}
    vim.cmd('set hlg=xy')
    out[#out + 1] = {pcall(vim.cmd, 'let &helplang = g:probe_value'), vim.o.hlg}
    vim.cmd('set hlg=xy')
    out[#out + 1] = {pcall(vim.cmd, 'setglobal hlg=' .. vim.fn.escape(value, ' ')), vim.o.hlg}
    return out
  end)
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
