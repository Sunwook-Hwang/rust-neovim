-- Editor-level :autocmd / :augroup scenarios for the removed CommandHost callbacks: message
-- (the listing, E471, E1155), last_set ("Last set from" under :verbose), expand_env ($VAR in
-- patterns) and expand_script (<sfile> in patterns). The same script runs on the C and the
-- Rust editor.
local P = dofile(os.getenv('REOVIM_CONTRACT_PRELUDE'))
vim.env.CONTRACT_DIR = 'envdir'
vim.fn.writefile({
  'augroup contract',
  'autocmd User <sfile>:h/*.c let g:from_script = 1',
  'autocmd User $CONTRACT_DIR/*.h let g:from_env = 1',
  'augroup END',
}, 'script.vim')
local function listing(command)
  return P.ex(command)
end
P.record('source', function()
  P.reset(); vim.cmd('source script.vim')
  return { listing('autocmd contract User'), listing('verbose autocmd contract User') }
end)
for _, command in ipairs({
  'autocmd contract User $CONTRACT_DIR/x.c let g:a = 1',
  'autocmd contract User ~/x.c let g:a = 1',
  'autocmd contract User $UNSET_CONTRACT/x.c let g:a = 1',
  'autocmd contract User',
  'autocmd contract * x',
  'autocmd * x let g:a = 1',
  'autocmd contract',
  'autocmd',
  'autocmd! contract',
  'autocmd contract User x',
  'autocmd contract User x ++once ++nested let g:a = 1',
  'autocmd contract User x ++once ++once let g:a = 1',
  'augroup contract | autocmd User y let g:b = 2 | augroup END',
}) do
  for _, verbose in ipairs({ 0, 1 }) do
    P.record(command .. ' ' .. verbose, function()
      P.reset()
      vim.api.nvim_create_autocmd('User', { group = P.group, pattern = 'x', command = 'let g:x = 1', desc = 'desc' })
      vim.o.verbose = verbose
      local out = P.ex(command)
      vim.o.verbose = 0
      return { out, listing('autocmd contract'), listing('verbose autocmd contract User') }
    end)
  end
end
P.record('expand env pattern', function()
  P.reset(); vim.cmd('autocmd contract User $CONTRACT_DIR/*.c let g:env = 1')
  vim.g.env = 0; vim.cmd('doautocmd contract User envdir/z.c')
  return { vim.g.env, listing('autocmd contract User') }
end)
P.finish()
