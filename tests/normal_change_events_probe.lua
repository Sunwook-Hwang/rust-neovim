-- Exercise Normal-mode event bookkeeping across real input and reentrant callbacks.
local root = vim.fs.dirname(vim.fs.dirname(debug.getinfo(1, 'S').source:sub(2)))
local build = vim.fs.dirname(vim.fs.dirname(assert(os.getenv('NVIM_PRG'))))
package.path = root .. '/upstream/neovim/?.lua;' .. build .. '/?.lua;' .. package.path
local n = require('test.functional.testnvim')()
local report = {}

for _, event in ipairs({ 'CursorMoved', 'TextChanged', 'BufModifiedSet', 'WinScrolled', 'WinResized' }) do
  n.clear({merge = false, args = {'--embed', '--headless', '-u', 'NONE', '-i', 'NONE', '-n'}})
  n.api.nvim_ui_attach(80, 24, { rgb = true, ext_linegrid = true })
  n.exec_lua([[
    vim.o.hidden = true
    local lines = {}
    for i = 1, 80 do lines[i] = 'line ' .. i end
    vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
    vim.bo.modified = false
    first = vim.api.nvim_get_current_win()
    vim.cmd('vnew')
    second = vim.api.nvim_get_current_win()
    vim.api.nvim_set_current_win(first)
    trace = {}
    vim.api.nvim_create_autocmd(..., { callback = function(ev)
      if not armed then return end
      local win = vim.api.nvim_get_current_win()
      trace[#trace + 1] = {ev.event, win == first, ev.buf, vim.fn.line('.'), vim.bo.modified}
      if #trace == 1 then vim.api.nvim_set_current_win(second) end
    end })
  ]], event)
  n.poke_eventloop()
  n.exec_lua('armed = true')
  if event == 'CursorMoved' then
    n.feed('j')
  elseif event == 'TextChanged' or event == 'BufModifiedSet' then
    n.feed('x')
  elseif event == 'WinScrolled' then
    n.feed('40Gzt')
  else
    n.command('vertical resize -5')
  end
  n.poke_eventloop()
  assert(n.exec_lua('return #trace > 0 and vim.api.nvim_get_current_win() == second'), event)
  -- Returning to the original window exposes which buffer/window was marked as handled.
  n.exec_lua('vim.api.nvim_set_current_win(first)')
  n.poke_eventloop()
  report[#report + 1] = n.exec_lua('return trace')
  n.get_session():close()
end

local output = assert(io.open(assert(os.getenv('REOVIM_REPORT')), 'w'))
output:write(vim.json.encode(report))
output:close()
os.exit(0)
