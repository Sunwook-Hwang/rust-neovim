-- Changedtick notifications preserve old/new values and watcher reentrancy.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
vim.cmd([[
function! ReovimTickObserver(dict, key, change) abort
  call add(g:tick_events, [a:key, a:change.old, a:change.new, b:changedtick])
  if g:tick_remove
    call dictwatcherdel(a:dict, 'changedtick', function('ReovimTickObserver'))
  endif
  if g:tick_reenter
    try
      call setline(1, 'reentrant')
    catch
      call add(g:tick_errors, v:exception)
    endtry
  endif
endfunction
]])
for _, watched in ipairs({false, true}) do
  for _, remove in ipairs({false, true}) do
    for _, reenter in ipairs({false, true}) do
      record(tostring(watched)..':'..tostring(remove)..':'..tostring(reenter), function()
        vim.cmd('enew!')
        vim.g.tick_events, vim.g.tick_errors = {}, {}
        vim.g.tick_remove, vim.g.tick_reenter = remove and 1 or 0, reenter and 1 or 0
        if watched then vim.cmd([[call dictwatcheradd(b:, 'changedtick', function('ReovimTickObserver'))]]) end
        local start = vim.b.changedtick
        for _, text in ipairs({'first', '한글🙂', 'last'}) do vim.fn.setline(1, text) end
        vim.cmd('undo')
        vim.cmd('redo')
        local result = {vim.b.changedtick - start, vim.g.tick_events, vim.g.tick_errors, vim.api.nvim_buf_get_lines(0,0,-1,false)}
        if watched and not remove then vim.cmd([[call dictwatcherdel(b:, 'changedtick', function('ReovimTickObserver'))]]) end
        return result
      end)
    end
  end
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
