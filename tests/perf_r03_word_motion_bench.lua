-- Benchmark driver for perf round 3 (not part of `make verify`).
-- Usage: nvim --headless -u NONE -i NONE -l tests/perf_r03_word_motion_bench.lua <file> [repeat]
-- Prints the milliseconds spent in 10x `10000b` from the end plus 10x `10000e` from the
-- start of <file>, summed over [repeat] rounds.
local file, n = arg[1], tonumber(arg[2] or '1')
vim.cmd('silent edit! ' .. vim.fn.fnameescape(file))
local total = 0
for _ = 1, n do
  local t0 = vim.uv.hrtime()
  vim.cmd('normal! G')
  for _ = 1, 10 do vim.cmd('normal! 10000b') end
  vim.cmd('normal! gg')
  for _ = 1, 10 do vim.cmd('normal! 10000e') end
  total = total + (vim.uv.hrtime() - t0) / 1e6
end
io.stdout:write(string.format('%.3f\n', total))
vim.cmd('qa!')
