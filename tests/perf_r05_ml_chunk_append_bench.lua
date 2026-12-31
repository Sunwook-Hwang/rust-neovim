-- Benchmark driver for perf round 5 (not part of `make verify`).
-- Usage: nvim --headless -u NONE -i NONE -l tests/perf_r05_ml_chunk_append_bench.lua <file> [repeat]
-- Prints the milliseconds spent in `:edit! <file>` plus `ggVGy` and `Gp` (put the whole
-- file after itself), summed over [repeat] rounds.
local file, n = arg[1], tonumber(arg[2] or '1')
local total = 0
for _ = 1, n do
  local t0 = vim.uv.hrtime()
  vim.cmd('silent edit! ' .. vim.fn.fnameescape(file))
  vim.cmd('normal! ggVGy')
  vim.cmd('normal! Gp')
  total = total + (vim.uv.hrtime() - t0) / 1e6
end
io.stdout:write(string.format('%.3f\n', total))
vim.cmd('qa!')
