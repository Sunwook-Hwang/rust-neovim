-- usage: rvi --headless -u NONE -l tests/benchmarks/change_insert_long_line.lua <linelen> <char|str|repl> <keys>
local n, mode, k = tonumber(arg[1]), arg[2], tonumber(arg[3])
vim.o.undolevels = -1
vim.api.nvim_buf_set_lines(0, 0, -1, false, { string.rep('a', n) })
vim.api.nvim_win_set_cursor(0, { 1, math.floor(n / 2) })
local cmd = ({ char = 'normal! ix', str = 'normal! ixy', repl = 'normal! Rx' })[mode]
local t0 = vim.uv.hrtime()
for _ = 1, k do
  vim.cmd(cmd)
end
local t1 = vim.uv.hrtime()
local line = vim.api.nvim_get_current_line()
io.stdout:write(string.format('%s n=%d k=%d wall_ms=%.2f len=%d\n', mode, n, k, (t1 - t0) / 1e6, #line))
vim.cmd('qa!')
