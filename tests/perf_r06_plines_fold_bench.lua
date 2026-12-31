-- Benchmark driver for perf round 6 (not part of `make verify`).
-- Usage: nvim --headless -u NONE -i NONE -l tests/perf_r06_plines_fold_bench.lua [repeat]
-- Prints the milliseconds spent inserting 100,000 lines one at a time with
-- nvim_buf_set_lines() into a new buffer, summed over [repeat] rounds.
local n = tonumber(arg[1] or '1')
local total = 0
for _ = 1, n do
  vim.cmd('enew!')
  local t0 = vim.uv.hrtime()
  for i = 0, 99999 do vim.api.nvim_buf_set_lines(0, i, i, false, { 'line ' .. i }) end
  total = total + (vim.uv.hrtime() - t0) / 1e6
end
io.stdout:write(string.format('%.3f\n', total))
vim.cmd('qa!')
