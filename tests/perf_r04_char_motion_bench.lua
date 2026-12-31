-- Benchmark driver for perf round 4 (not part of `make verify`).
-- Usage: nvim --headless -u NONE -i NONE -l tests/perf_r04_char_motion_bench.lua <file> [repeat]
-- Prints the milliseconds spent in 10x `30000<Space>` from the start plus 10x `30000<BS>`
-- from the end of <file> (default 'whichwrap' wraps both), summed over [repeat] rounds.
local file, n = arg[1], tonumber(arg[2] or '1')
vim.cmd('silent edit! ' .. vim.fn.fnameescape(file))
local total = 0
for _ = 1, n do
  local t0 = vim.uv.hrtime()
  vim.cmd('normal! gg')
  for _ = 1, 10 do vim.cmd('normal! 30000 ') end
  vim.cmd('normal! G$')
  for _ = 1, 10 do vim.cmd('normal! 30000\b') end
  total = total + (vim.uv.hrtime() - t0) / 1e6
end
io.stdout:write(string.format('%.3f\n', total))
vim.cmd('qa!')
