-- Editor-level registration scenarios for the removed RegistrationHost callbacks:
-- find_buffer / invalid_buffer (<buffer=N>, E680), pattern_regex / compile (glob patterns),
-- get_mode (ModeChanged starts from the current mode), use_tab / unuse_tab / snapshot
-- (WinScrolled / WinResized start from a snapshot of every tab), lua_context (Lua-defined
-- autocommands' script context), verbose_enter / verbose_message / verbose_leave
-- ("auto-removing autocommand" when a buffer goes away). The same script runs on the C and
-- the Rust editor.
local P = dofile(os.getenv('REOVIM_CONTRACT_PRELUDE'))
local function listing() return P.ex('verbose autocmd contract') end
-- find_buffer / invalid_buffer.
for _, spec in ipairs({ '<buffer>', '<buffer=1>', '<buffer=999>', '<buffer=0>', '<buffer=abc>', '<buffer=1>,*.c' }) do
  P.record('buffer ' .. spec, function()
    P.reset()
    return { P.ex('autocmd contract User ' .. spec .. ' let g:hit = 1'), listing(),
             P.ex('autocmd! contract User ' .. spec), listing() }
  end)
end
-- pattern_regex / compile: glob patterns matched on :doautocmd.
for _, pattern in ipairs({ '*.c', '*.{c,h}', '[ab]*.txt', 'x\\,y', '**/deep/*', 'a?c', '\\(x\\)' }) do
  P.record('pattern ' .. pattern, function()
    P.reset(); vim.g.hit = 0
    vim.cmd('autocmd contract User ' .. pattern .. ' let g:hit += 1')
    for _, name in ipairs({ 'f.c', 'f.h', 'a.txt', 'c.txt', 'x,y', 'top/deep/f', 'abc', 'x' }) do
      vim.cmd('silent! doautocmd contract User ' .. vim.fn.fnameescape(name))
    end
    return { vim.g.hit, listing() }
  end)
end
-- get_mode: registering ModeChanged records the current mode first.
P.record('modechanged', function()
  P.reset()
  vim.api.nvim_create_autocmd('ModeChanged', { group = P.group, callback = function()
    P.trace(vim.v.event.old_mode, vim.v.event.new_mode)
  end })
  vim.cmd('normal! v'); vim.cmd('normal! \27'); vim.cmd('startinsert'); vim.cmd('stopinsert')
  return vim.fn.mode()
end)
-- use_tab / unuse_tab / snapshot: WinScrolled / WinResized registered with two tabs.
vim.api.nvim_buf_set_lines(0, 0, -1, false, vim.fn.map(vim.fn.range(1, 200), 'string(v:val)'))
vim.cmd('tabnew'); vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'tab2' }); vim.cmd('tabprevious')
P.record('winscrolled', function()
  P.reset()
  vim.api.nvim_create_autocmd({ 'WinScrolled', 'WinResized' }, { group = P.group, callback = function(args)
    P.trace(args.event, vim.v.event)
  end })
  -- Without an attached UI the events do not fire; both editors must agree on that.
  vim.cmd('normal! 50\5'); vim.wait(50, function() return false end, 10)
  vim.cmd('split'); vim.wait(50, function() return false end, 10)
  vim.cmd('only'); vim.wait(50, function() return false end, 10)
  return { vim.fn.line('w0'), vim.fn.tabpagenr('$') }
end)
-- lua_context: script context of Lua-defined autocommands.
P.record('lua context', function()
  P.reset()
  vim.api.nvim_create_autocmd('User', { group = P.group, pattern = 'lua', command = 'let g:x = 1' })
  vim.cmd('lua vim.cmd("autocmd contract User lua2 let g:y = 1")')
  return { listing(), vim.api.nvim_get_autocmds({ group = P.group }) }
end)
-- verbose_*: buffer-local autocommands are removed with their buffer.
for _, verbose in ipairs({ 0, 6 }) do
  P.record('auto-remove ' .. verbose, function()
    P.reset(); vim.cmd('enew')
    local buf = vim.api.nvim_get_current_buf()
    vim.cmd('autocmd contract User <buffer> let g:z = 1')
    vim.cmd('autocmd contract BufEnter <buffer> let g:z = 2')
    vim.o.verbose = verbose
    local out = P.ex('bwipe! ' .. buf)
    vim.o.verbose = 0
    return { out, listing() }
  end)
end
P.finish()
