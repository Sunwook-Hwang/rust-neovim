-- Real Vimscript loops; setup and Lua marshalling stay outside timing.
local report = {}
local profile = vim.env.REOVIM_EXPRESSION_PROFILE
local function bench(name, setup, body, check)
  if profile and profile ~= name then return end
  vim.cmd(setup)
  local start = vim.uv.hrtime()
  vim.cmd(('for pass in range(1, %d)\n%s\nendfor'):format(profile and 100000 or 20, body))
  report[name] = (vim.uv.hrtime() - start) / 1e6
  assert(vim.fn.eval(check) == 1, name)
end
bench('range', 'let g:out = []', 'let g:out = range(0, 25599)', 'len(g:out) == 25600 && g:out[-1] == 25599')
bench('count', 'let g:values = repeat(range(0, 255), 100)', 'let g:out = count(g:values, 17)', 'g:out == 100')
bench('index', 'let g:values = range(0, 25599)', 'let g:out = index(g:values, 25599)', 'g:out == 25599')
bench('minmax', 'let g:values = range(0, 25599)', 'let g:out = max(g:values) + min(g:values)', 'g:out == 25599')
bench('repeat', 'let g:values = range(0, 255)', 'let g:out = repeat(g:values, 100)', 'len(g:out) == 25600 && g:out[-1] == 255')
bench('join', 'let g:values = range(0, 4999)', "let g:out = join(g:values, ',')", "len(g:out) == 23889 && strpart(g:out, 0, 7) == '0,1,2,3'")
bench('items', 'let g:values = {}\nfor i in range(1, 1000)\nlet g:values[string(i)] = i\nendfor', 'let g:out = items(g:values)', 'len(g:out) == 1000')
bench('map', 'let g:values = range(0, 1999)', "let g:out = map(copy(g:values), 'v:val + 1')", 'len(g:out) == 2000 && g:out[-1] == 2000')
bench('filter', 'let g:values = range(0, 1999)', "let g:out = filter(copy(g:values), 'v:val % 2')", 'len(g:out) == 1000 && g:out[0] == 1')
bench('reduce', 'let g:values = range(0, 1999)', 'let g:out = reduce(g:values, {a, b -> a + b}, 0)', 'g:out == 1999000')
if vim.env.REOVIM_REPORT then
  vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
else
  io.stdout:write(vim.json.encode(report), '\n')
end
vim.cmd('qa!')
