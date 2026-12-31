-- getreg(), getregtype() and getreginfo() without a register name use
-- v:register; results and errors must match the C editor.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
vim.fn.setreg('"', 'unnamed text')
vim.fn.setreg('a', {'register a'}, 'l')
vim.fn.setreg('b', 'register b', 'b12')
local expressions = {
  'getreg()', 'getregtype()', 'getreginfo()', 'v:register',
  '[getreg(), getregtype(), getreginfo()]',
  "map(['a', 'b', '', 'zz', '\"'], 'getreg()')",
  "map(['a', 'b'], 'getregtype()')",
  "map(['a', 'b'], 'getreginfo()')",
  "map([1, 2.5, [], {}], 'getreg()')",
  "filter(['a', 'b'], 'getreg() ==# \"unnamed text\"')",
  "map({'k': 'a'}, 'getreg()')",
  "getreg('a')", "getregtype('b')", "getreginfo('a')", "getreg('')", 'getreg([])',
}
for _, expression in ipairs(expressions) do
  record(expression, function()
    vim.v.errmsg = ''
    local result = {pcall(vim.api.nvim_exec2, 'echo string(' .. expression .. ')', {output = true})}
    return {result, vim.v.errmsg}
  end)
end
-- v:register is set while a mapping with a register prefix runs.
record('mapping with a register prefix', function()
  vim.cmd([[nnoremap <expr> Q execute('let g:probe = [v:register, getreg(), getregtype(), getreginfo()]')]])
  local out = {}
  for _, keys in ipairs({'Q', '"aQ', '"bQ', '"zQ'}) do
    vim.g.probe = nil
    vim.api.nvim_feedkeys(keys, 'xt', false)
    out[#out + 1] = vim.g.probe
  end
  return out
end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
