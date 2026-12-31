-- Benchmark driver for perf round 2 (not part of `make verify`).
-- Usage: nvim --headless -u NONE -i NONE -l tests/perf_r02_read_utf8_bench.lua <file> [repeat]
-- Prints the milliseconds spent in `:edit!` of <file>, summed over [repeat] reads.
local file, n = arg[1], tonumber(arg[2] or '1')
local total = 0
for _ = 1, n do
  local t0 = vim.uv.hrtime()
  vim.cmd('silent edit! ' .. vim.fn.fnameescape(file))
  total = total + (vim.uv.hrtime() - t0) / 1e6
end
io.stdout:write(string.format('%.3f\n', total))
vim.cmd('qa!')
