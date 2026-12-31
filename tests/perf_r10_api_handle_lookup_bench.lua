-- Benchmark driver for perf round 10 (not part of `make verify`).
-- Usage: nvim --headless -u NONE -i NONE -l tests/perf_r10_api_handle_lookup_bench.lua <case>
-- <case>: line_count | win_get_buf | handles | current_buf. Prints elapsed milliseconds.
local case = arg[1]
local a = vim.api
local b, w = a.nvim_get_current_buf(), a.nvim_get_current_win()
local body = ({
  line_count = function() for _ = 1, 3000000 do a.nvim_buf_line_count(b) end end,
  win_get_buf = function() for _ = 1, 3000000 do a.nvim_win_get_buf(w) end end,
  handles = function() for _ = 1, 1000000 do a.nvim_buf_line_count(b) a.nvim_win_get_buf(w) end end,
  -- Handle 0 resolves to the current buffer without a map lookup (unchanged path).
  current_buf = function() for _ = 1, 3000000 do a.nvim_buf_line_count(0) end end,
})[case]
local t0 = vim.uv.hrtime()
body()
io.stdout:write(string.format('%.3f\n', (vim.uv.hrtime() - t0) / 1e6))
vim.cmd('qa!')
