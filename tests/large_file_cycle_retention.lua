-- 60k-line open/edit/undo/wipe cycles with treesitter; prints physical footprint deltas.
local dir = assert(os.getenv('CYCLE_DIR'))
local function fp()
  local out = vim.fn.system({ 'footprint', '-p', tostring(vim.fn.getpid()), '-f', 'bytes' })
  return tonumber(out:match('Footprint: (%d+) B'))
end
local lines = {}
for i = 1, 60000 do
  lines[i] = ('local value_%d = "x %d"'):format(i, i)
end
vim.fn.writefile(lines, dir .. '/large.lua')
lines = nil
collectgarbage('collect')
local start = fp()
local peak = start
for _ = 1, 2 do
  vim.cmd('edit ' .. dir .. '/large.lua')
  vim.treesitter.start(0, 'lua')
  local parser = vim.treesitter.get_parser(0, 'lua')
  parser:parse()
  for i = 1, 20 do
    vim.api.nvim_buf_set_lines(0, 30000 + i, 30001 + i, false, { ('local edited_%d = %d'):format(i, i) })
    parser:parse()
  end
  vim.cmd('silent undo')
  peak = math.max(peak, fp())
  vim.cmd('bwipeout!')
end
collectgarbage('collect')
collectgarbage('collect')
-- On a busy machine what was freed can come back to the system a moment later: look again for 3 s.
local last, looks = fp(), 1
while last - start > (peak - start) / 2 and looks < 15 do
  vim.wait(200)
  collectgarbage('collect')
  last, looks = fp(), looks + 1
end
io.stdout:write(('CYCLE start %d peak %d end %d looks %d\n'):format(start, peak, last, looks))
