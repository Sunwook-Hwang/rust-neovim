-- Benchmark driver for perf round 7 (not part of `make verify`).
-- Usage: nvim --headless -u NONE -i NONE -l tests/perf_r07_breakindent_bench.lua [prose|long] [repeat]
-- Prints the milliseconds spent redrawing a 'wrap' + 'breakindent' window after jumping to
-- different lines ({N}Gzz + :redraw!), summed over [repeat] rounds.
--   prose: 20,000 list-item lines of 120 to 520 bytes, 120x60 screen, 600 redraws.
--   long:  200 lines of about 55,000 bytes, 200x60 screen, 200 redraws.
local mode, n = arg[1] or 'prose', tonumber(arg[2] or '1')
local lines, jumps = {}, {}
if mode == 'long' then
  vim.o.columns, vim.o.lines = 200, 60
  for i = 1, 200 do lines[i] = (' '):rep(i % 5 * 2) .. ('abcdefgh é ' .. i .. ' '):rep(4000) end
  for i = 1, 200 do jumps[i] = i % 199 + 1 end
else
  vim.o.columns, vim.o.lines = 120, 60
  for i = 1, 20000 do
    lines[i] = (' '):rep(i % 3 * 4) .. ('- item %d '):format(i)
      .. ('lorem ipsum dolor sit amet, consectetur adipiscing elit '):rep(2 + i % 9)
  end
  for i = 1, 600 do jumps[i] = i * 97 % 19000 + 1 end
end
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
vim.wo.wrap, vim.wo.breakindent, vim.wo.linebreak, vim.o.showbreak = true, true, true, '> '
local total = 0
for _ = 1, n do
  local t0 = vim.uv.hrtime()
  for _, l in ipairs(jumps) do
    vim.cmd('normal! ' .. l .. 'Gzz')
    vim.cmd('redraw!')
  end
  total = total + (vim.uv.hrtime() - t0) / 1e6
end
io.stdout:write(string.format('%.3f\n', total))
vim.cmd('qa!')
