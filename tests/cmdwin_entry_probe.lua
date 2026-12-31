-- Inspect the mode with a fast RPC request even if the editor is waiting for Enter.
local root = vim.fs.dirname(vim.fs.dirname(debug.getinfo(1, 'S').source:sub(2))) .. '/upstream/neovim'
local binary = assert(os.getenv('NVIM_PRG'))
local build = vim.fs.dirname(vim.fs.dirname(binary))
package.path = root .. '/?.lua;' .. build .. '/?.lua;' .. package.path
local n = require('test.functional.testnvim')()
local rows = {}
for _, height in ipairs({7, 24}) do
  n.clear()
  n.api.nvim_ui_attach(12, height, {ext_linegrid = true})
  n.feed('q:')
  local mode = n.api.nvim_get_mode()
  assert(mode.mode == 'n', vim.inspect(mode))
  local kind = n.fn.getcmdwintype()
  assert(kind == ':', vim.inspect(kind))
  rows[#rows + 1] = {height, mode.mode, kind}
  n.get_session():close()
end
local file = assert(io.open(assert(os.getenv('REOVIM_REPORT')), 'w'))
file:write(vim.json.encode(rows))
file:close()
os.exit(0)
