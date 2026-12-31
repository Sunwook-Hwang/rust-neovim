-- Differential parity probe for:
-- 1. `:ls` / `:buffers` path display (relative/full path for normal buffers, basename for help buffers)
-- 2. `vim.treesitter.language.inspect()` symbol table (skips TSSymbolTypeAuxiliary=3, keeps Supertype=2)
local report = {}

-- 1. `:ls` / `:buffers`
local root = vim.fn.getcwd()
vim.fn.mkdir(root .. '/sub/deep', 'p')
vim.fn.mkdir(root .. '/other', 'p')
vim.fn.writefile({'hello'}, root .. '/sub/deep/h1.txt')
vim.fn.writefile({'world'}, root .. '/other/h2.txt')

vim.cmd('edit ' .. vim.fn.fnameescape(root .. '/sub/deep/h1.txt'))
vim.cmd('edit ' .. vim.fn.fnameescape(root .. '/other/h2.txt'))
vim.cmd('edit /etc/hosts')
vim.cmd('cd ' .. vim.fn.fnameescape(root .. '/other'))

local function normalize(s)
  local escaped_root = vim.pesc(root)
  local real_root = vim.uv.fs_realpath(root)
  s = s:gsub(escaped_root, '<ROOT>')
  if real_root and real_root ~= root then
    s = s:gsub(vim.pesc(real_root), '<ROOT>')
  end
  return s
end

report[#report + 1] = {'ls_normal', normalize(vim.api.nvim_exec2('ls', {output = true}).output)}
report[#report + 1] = {'buffers_normal', normalize(vim.api.nvim_exec2('buffers', {output = true}).output)}

-- Help buffer should still display only its basename.
vim.cmd('help index')
report[#report + 1] = {'ls_with_help', normalize(vim.api.nvim_exec2('ls!', {output = true}).output)}

-- 2. `vim.treesitter.language.inspect('lua')`
local info = vim.treesitter.language.inspect('lua')
local keys = {}
for k, _ in pairs(info.symbols) do
  keys[#keys + 1] = k
end
table.sort(keys)
local sorted_symbols = {}
for _, k in ipairs(keys) do
  sorted_symbols[#sorted_symbols + 1] = {k, info.symbols[k]}
end
report[#report + 1] = {'ts_lua_count', #keys}
report[#report + 1] = {'ts_lua_expression', info.symbols.expression == true}
report[#report + 1] = {'ts_lua_chunk_repeat1', info.symbols.chunk_repeat1 == nil}
report[#report + 1] = {'ts_lua_symbols', sorted_symbols}

vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
