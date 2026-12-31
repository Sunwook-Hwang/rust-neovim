-- Benchmark driver for perf round 13 (backtracking '.' repeats, lazy and greedy).
-- Usage: BENCH=<workload> BENCH_DATA=<dir> BENCH_OUT=<file> nvim --headless -u NONE -i NONE -l this.lua
-- BENCH_DATA holds long.txt (200 lines of about 55k mostly ASCII bytes with 'é')
-- and big.txt (200k short mixed lines). Writes the elapsed milliseconds of the body
-- (process CPU time instead of wall time when BENCH_CPU is set).
local D = vim.env.BENCH_DATA
local function edit(f) vim.cmd('silent edit! ' .. D .. '/' .. f) end
local function sub(file, re, cmd)
  return { setup = function() vim.o.regexpengine = re edit(file) end, body = function() vim.cmd(cmd) end }
end
local W = {
  long_lazy1 = sub('long.txt', 1, [[silent %s/a.\{-}h/Q/ge]]),
  long_lazy_bound1 = sub('long.txt', 1, [[silent %s/a.\{-2,40}h/Q/ge]]),
  long_dotstar1 = sub('long.txt', 1, [[silent %s/a.*h/Q/e]]),
  long_count1 = sub('long.txt', 1, [[silent %s/a.\{6}h/Q/ge]]),
  s_lazy1 = sub('big.txt', 1, [[silent %s/a.\{-}z/Q/ge]]),
  s_dotstar1 = sub('big.txt', 1, [[silent %s/.*delta//e]]),
  s_lazy0 = sub('big.txt', 0, [[silent %s/a.\{-}z/Q/ge]]),
}
local function now()
  if vim.env.BENCH_CPU then
    local r = vim.uv.getrusage()
    return (r.utime.sec + r.stime.sec) * 1e3 + (r.utime.usec + r.stime.usec) / 1e3
  end
  return vim.uv.hrtime() / 1e6
end
local w = W[vim.env.BENCH]
w.setup()
local t0 = now()
w.body()
vim.fn.writefile({ string.format('%.3f', now() - t0) }, vim.env.BENCH_OUT)
vim.cmd('qa!')
