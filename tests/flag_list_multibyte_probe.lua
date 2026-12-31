-- `:set` on options that are lists of one-byte flags removes flags that occur
-- twice. The C editor looks for a later occurrence with vim_strchr(), which
-- takes a byte above 0x7f as a character, so multibyte text is left alone.
-- The stored value, the reported value and the E539 text must match C.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local function bytes(text) return {text:byte(1, -1)} end
local values = {'', 'a', 'aa', 'a:a', 'abcabc', ' \t!@*-+;:,./?', 'é', 'éé', 'é:è', 'éè', 'èé', 'aéaé', '漢字漢', '漢漢', '字漢字漢',
  'éa漢aé', 'Ã', 'ÃÃ', 'ÃÃ', 'Ãé', 'éÃ', 'Â©©', '©Â©', '\195', '\195\195', '\169\195\169', '\169,\170,\169',
  '\195\131\195', '\255\255', 'a\255a\255', '😀😀', '😀x😀', 'é,é', 'b,é,é', 'b,s,b', 'b,s,<,b,>,s', ',,', 'b,,s'}
local options = {'breakat', 'cpoptions', 'formatoptions', 'shortmess', 'concealcursor', 'mouse', 'whichwrap'}
for _, name in ipairs(options) do
  for _, value in ipairs(values) do
    record(name .. ' ' .. table.concat(bytes(value), ' '), function()
      local out = {}
      for _, operator in ipairs({'=', '+=', '^=', '-='}) do
        vim.cmd('set ' .. name .. '&')
        local result = {pcall(vim.api.nvim_exec2, 'set ' .. name .. operator .. vim.fn.escape(value, ' \t|\\"'), {output = true})}
        out[#out + 1] = {result, bytes(vim.o[name]), (vim.fn.execute('set ' .. name .. '?'):gsub('\n\tLast set from.*', ''))}
      end
      vim.cmd('set ' .. name .. '&')
      return out
    end)
  end
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
