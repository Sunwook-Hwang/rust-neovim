-- Editor-level registry scenarios for the removed RegistryHost `free_regex` (vim_regfree on
-- deleted patterns) and the registry contents: nvim_get_autocmds after add / delete by id /
-- delete by pattern / group delete, handler strings for command, Vimscript and Lua callbacks,
-- patterns re-added after their compiled regex was freed. The same script runs on the C and
-- the Rust editor.
local P = dofile(os.getenv('REOVIM_CONTRACT_PRELUDE'))
vim.cmd('function! ContractHandler(...)\nreturn 0\nendfunction')
local function contents()
  local out = {}
  for _, ac in ipairs(vim.api.nvim_get_autocmds({ group = P.group })) do
    ac.id = nil -- ids are compared through the deletion results
    out[#out + 1] = ac
  end
  return out
end
local function populate()
  local ids = {}
  ids[#ids + 1] = vim.api.nvim_create_autocmd({ 'User', 'BufEnter' }, { group = P.group, pattern = { '*.c', 're*.[ch]' }, command = 'let g:a = 1', desc = 'cmd' })
  ids[#ids + 1] = vim.api.nvim_create_autocmd('User', { group = P.group, pattern = 're*.[ch]', callback = 'ContractHandler', desc = 'vimscript' })
  ids[#ids + 1] = vim.api.nvim_create_autocmd('User', { group = P.group, pattern = 'x', callback = function() end, desc = 'lua', once = true })
  ids[#ids + 1] = vim.api.nvim_create_autocmd('User', { group = P.group, buffer = 0, command = 'let g:b = 2' })
  return ids
end
P.record('contents', function() P.reset(); populate(); return { contents(), P.ex('autocmd contract') } end)
for index = 1, 4 do
  P.record('delete id ' .. index, function()
    P.reset(); local ids = populate()
    local ok = pcall(vim.api.nvim_del_autocmd, ids[index])
    local again = pcall(vim.api.nvim_del_autocmd, ids[index])
    return { ok, again, contents() }
  end)
end
for _, command in ipairs({ 'autocmd! contract User *.c', 'autocmd! contract User re*.[ch]',
                           'autocmd! contract User', 'autocmd! contract', 'autocmd! contract * x' }) do
  P.record(command, function()
    P.reset(); populate(); vim.g.a = 0
    local out = P.ex(command)
    -- Re-add a deleted pattern: its regex was freed and must compile and match again.
    vim.cmd('autocmd contract User re*.[ch] let g:a += 1')
    vim.cmd('silent! doautocmd contract User rex.c')
    return { out, contents(), vim.g.a }
  end)
end
P.record('group delete', function()
  P.reset(); vim.api.nvim_create_augroup('contract-other', { clear = true })
  vim.api.nvim_create_autocmd('User', { group = 'contract-other', pattern = 'x', command = 'let g:c = 1' })
  local out = P.ex('augroup! contract-other')
  return { out, P.ex('autocmd User x'), pcall(vim.api.nvim_get_autocmds, { group = 'contract-other' }) }
end)
P.record('clear during run', function()
  P.reset(); vim.g.a = 0
  vim.api.nvim_create_autocmd('User', { group = P.group, pattern = 'y*', callback = function()
    vim.api.nvim_clear_autocmds({ group = P.group }); vim.g.a = vim.g.a + 1
  end })
  vim.api.nvim_create_autocmd('User', { group = P.group, pattern = 'y*', command = 'let g:a += 10' })
  vim.cmd('doautocmd contract User yes')
  vim.cmd('autocmd contract User y* let g:a += 100'); vim.cmd('doautocmd contract User yes')
  return { vim.g.a, contents() }
end)
P.finish()
