-- Uses upstream's RPC client to measure server-side redraw with a UI attached.
local root = vim.fs.dirname(vim.fs.dirname(debug.getinfo(1, 'S').source:sub(2)))
local binary = assert(os.getenv('NVIM_PRG'))
local build = vim.fs.dirname(vim.fs.dirname(binary))
package.path = root .. '/upstream/neovim/?.lua;' .. root .. '/build/reovim/?.lua;' .. package.path
local n = require('test.functional.testnvim')()
n.clear()
n.api.nvim_ui_attach(160, 50, {rgb = true, ext_linegrid = true})
local report = n.exec_lua([[
  vim.o.swapfile = false
  vim.o.laststatus = 0
  vim.o.showtabline = 0
  vim.o.cursorline = true
  local lines = {}
  for i = 1, 2000 do lines[i] = ('%04d 한글🙂é '):format(i) .. ('abcdefgh '):rep(20) end
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.cmd('redraw!')
  local report = {}
  local start = vim.uv.hrtime()
  for i = 1, 500 do
    vim.api.nvim_win_set_cursor(0, {(i % 40) + 1, 0})
    vim.cmd('redraw')
  end
  report.cursor_redraw_ms = (vim.uv.hrtime() - start) / 1e6
  start = vim.uv.hrtime()
  for i = 1, 500 do
    vim.api.nvim_buf_set_lines(0, 4, 5, false, {i % 2 == 0 and '가🙂 ' .. ('x'):rep(140) or 'A ' .. ('y'):rep(140)})
    vim.cmd('redraw')
  end
  report.wide_glyph_redraw_ms = (vim.uv.hrtime() - start) / 1e6
  start = vim.uv.hrtime()
  for _ = 1, 200 do vim.cmd('redraw!') end
  report.full_redraw_ms = (vim.uv.hrtime() - start) / 1e6
  return report
]])
n.get_session():close()
local file = assert(io.open(assert(os.getenv('REOVIM_REPORT')), 'w'))
file:write(vim.json.encode(report)); file:close()
os.exit(0)
