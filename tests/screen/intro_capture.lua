-- Usage: nvim --clean --headless -l intro_capture.lua <bin> <cols> <rows> [clean|config]
-- Prints the child's screen (one row per line) after attaching a UI with no file.
local bin, cols, rows, mode = arg[1], tonumber(arg[2]), tonumber(arg[3]), arg[4] or 'clean'
local cmd = mode == 'clean' and { bin, '--embed', '--clean' } or { bin, '--embed', '-i', 'NONE' }
local ch = vim.fn.jobstart(cmd, { rpc = true })
vim.rpcrequest(ch, 'nvim_ui_attach', cols, rows, { rgb = true })
vim.rpcrequest(ch, "nvim_command", "redraw")
local lines = vim.rpcrequest(ch, 'nvim_exec_lua', [[
  local out = {}
  for r = 1, vim.o.lines do
    local s = {}
    for c = 1, vim.o.columns do s[#s+1] = vim.fn.screenstring(r, c) end
    out[#out+1] = (table.concat(s):gsub('%s+$', ''))
  end
  return out
]], {})
io.stdout:write(table.concat(lines, '\n'), '\n')
vim.fn.jobstop(ch)
