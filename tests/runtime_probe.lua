-- Open a real Lua file through BufReadPost/FileType, as the file picker does.
local fixture = vim.env.REOVIM_REPORT .. '.lua'
vim.fn.writefile({'local message = "한글🙂"', 'return message'}, fixture)
vim.cmd('edit ' .. vim.fn.fnameescape(fixture))
assert(vim.bo.filetype == 'lua')
local parser = assert(vim.treesitter.get_parser(0, 'lua'))
local tree = parser:parse()[1]
assert(tree and not tree:root():has_error(), 'Lua parser could not parse the fixture')
assert(vim.treesitter.highlighter.active[vim.api.nvim_get_current_buf()], 'Lua highlighting did not start')
local languages = {'c', 'lua', 'vim', 'vimdoc', 'query', 'markdown', 'markdown_inline'}
for _, language in ipairs(languages) do
  assert(vim.treesitter.language.add(language), 'Missing runtime parser: ' .. language)
end
assert(vim.v.errmsg == '', vim.v.errmsg)
vim.fn.writefile({vim.json.encode({filetype = vim.bo.filetype, root = tree:root():type(),
                                 parsers = languages, highlighter = true})}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
