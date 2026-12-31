-- Benchmark driver for perf round 1 (not part of `make verify`).
-- Usage: nvim --headless -u NONE -i NONE -l tests/perf_r01_map_slot_copy_bench.lua <file> <case>
-- <case>: sort | sort_small | sort_i | sort_n | set_text. Prints elapsed milliseconds.
local file, case = arg[1], arg[2]
vim.cmd('silent edit! ' .. vim.fn.fnameescape(file))
if case == 'sort_small' then vim.cmd('silent 2001,$d') end
local body = ({
  sort = function() vim.cmd('sort') end,
  sort_small = function() for _ = 1, 20 do vim.cmd('sort') vim.cmd('sort!') end end,
  sort_i = function() vim.cmd('sort i') end,
  sort_n = function() vim.cmd('sort n') end,
  set_text = function() for i = 0, 49999 do vim.api.nvim_buf_set_text(0, i, 0, i, 0, {'X'}) end end,
})[case]
local t0 = vim.uv.hrtime()
body()
io.stdout:write(string.format('%.3f\n', (vim.uv.hrtime() - t0) / 1e6))
vim.cmd('qa!')
