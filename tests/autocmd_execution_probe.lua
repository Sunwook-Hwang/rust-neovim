-- Editor-level execution scenarios for the removed ExecutionHost callbacks: match_file /
-- full_name / tail (pattern matching on full and tail names, <afile> / <amatch>), translate /
-- verbose ("Executing ..." messages), lua (Lua callbacks, their errors and return values) and
-- apply (nested autocommands). The same script runs on the C and the Rust editor.
local P = dofile(os.getenv('REOVIM_CONTRACT_PRELUDE'))
vim.fn.mkdir('sub/deep', 'p')
local names = { 'a.c', 'sub/b.c', 'sub/deep/c.h', 'sub/../d.c', 'x.txt' }
for _, name in ipairs(names) do vim.fn.writefile({ name }, name) end
local function expand()
  return { vim.fn.fnamemodify(vim.fn.expand('<afile>'), ':.'), vim.fn.expand('<amatch>:t'),
           vim.fn.expand('<abuf>') ~= '' }
end
-- match_file / full_name / tail: which patterns match which buffer names.
for _, pattern in ipairs({ '*.c', '*/b.c', 'sub/*', 'sub/**/*.h', '*.[ch]', '{a,d}.c', 'x.txt', '*' }) do
  P.record('match ' .. pattern, function()
    P.reset()
    vim.api.nvim_create_autocmd('BufReadPost', { group = P.group, pattern = pattern, callback = function()
      P.trace(expand())
    end })
    for _, name in ipairs(names) do vim.cmd('silent! edit ' .. vim.fn.fnameescape(name)); vim.cmd('silent! bwipe!') end
    return #vim.g.trace
  end)
end
-- translate / verbose: the "Executing" and "autocommand" verbose lines.
for _, verbose in ipairs({ 0, 8, 9, 13 }) do
  for _, kind in ipairs({ 'command', 'lua' }) do
    P.record('verbose ' .. verbose .. ' ' .. kind, function()
      P.reset()
      vim.api.nvim_create_autocmd('User', { group = P.group, pattern = 'v*', desc = 'described',
        command = kind == 'command' and 'let g:hit = 1' or nil,
        callback = kind == 'lua' and function() vim.g.hit = 1 end or nil })
      vim.o.verbose = verbose
      local out = P.ex('doautocmd contract User verbose')
      vim.o.verbose = 0
      return out
    end)
  end
end
-- lua: errors, return values (true deletes the autocommand), event data.
for _, ret in ipairs({ 'nil', 'true', 'false', 'error', 'data' }) do
  P.record('lua ' .. ret, function()
    P.reset()
    vim.api.nvim_create_autocmd('User', { group = P.group, pattern = 'L', callback = function(args)
      P.trace(args.event, args.match, args.data)
      if ret == 'true' then return true elseif ret == 'false' then return false
      elseif ret == 'error' then error('lua-callback-boom', 0) end
    end })
    local ok, err = pcall(vim.api.nvim_exec_autocmds, 'User', { pattern = 'L', data = ret == 'data' and { 1, '目录' } or nil })
    local after = #vim.api.nvim_get_autocmds({ group = P.group })
    return { ok, err and tostring(err) or vim.NIL, after }
  end)
end
-- apply: nested autocommands run only with ++nested.
for _, nested in ipairs({ false, true }) do
  P.record('nested ' .. tostring(nested), function()
    P.reset()
    vim.api.nvim_create_autocmd('User', { group = P.group, pattern = 'outer', nested = nested,
      callback = function() P.trace('outer'); vim.cmd('doautocmd User inner'); vim.cmd('silent! edit a.c') end })
    vim.api.nvim_create_autocmd({ 'User', 'BufEnter' }, { group = P.group, pattern = { 'inner', '*.c' },
      callback = function(args) P.trace(args.event, vim.fn.fnamemodify(args.match, ':t')) end })
    vim.cmd('enew!')
    vim.api.nvim_exec_autocmds('User', { pattern = 'outer' })
    vim.cmd('silent! %bwipe!')
    return #vim.g.trace
  end)
end
P.finish()
