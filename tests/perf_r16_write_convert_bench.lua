-- Benchmark driver for perf round 16 (not part of `make verify`).
-- Usage: nvim --headless -u NONE -i NONE -l tests/perf_r16_write_convert_bench.lua <file> <fenc> <out> [repeat]
-- Opens <file>, sets 'fileencoding' to <fenc> (for example latin1, utf-16, ucs-2, ucs-4le)
-- and prints the milliseconds spent in `:write! <out>`, summed over [repeat] writes.
local file, fenc, out, n = arg[1], arg[2], arg[3], tonumber(arg[4] or '1')
vim.cmd('silent edit! ' .. vim.fn.fnameescape(file))
vim.bo.fileencoding = fenc
local total = 0
for _ = 1, n do
  local t0 = vim.uv.hrtime()
  vim.cmd('silent write! ' .. vim.fn.fnameescape(out))
  total = total + (vim.uv.hrtime() - t0) / 1e6
end
io.stdout:write(string.format('%.3f\n', total))
vim.cmd('qa!')
