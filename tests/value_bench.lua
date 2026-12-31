-- Connected Vimscript value/container work; keep Lua marshalling outside timed loops.
local report = {}
local profile = vim.env.REOVIM_VALUE_PROFILE
local function bench(name, setup, body, check)
  if profile and profile ~= name then return end
  vim.cmd(setup)
  local start = vim.uv.hrtime()
  vim.cmd(('for pass in range(1, %d)\n%s\nendfor'):format(profile and 10000 or 20, body))
  report[name] = (vim.uv.hrtime() - start) / 1e6
  assert(vim.fn.eval(check) == 1, name)
end
bench('list_blob', [=[let g:values = repeat(range(0, 255), 100)]=],
  [=[let g:blob = list2blob(g:values)]=], [=[len(g:blob) == 25600 && g:blob[255] == 255]=])
bench('blob_list', [=[let g:blob = list2blob(repeat(range(0, 255), 100))]=],
  [=[let g:values = blob2list(g:blob)]=], [=[len(g:values) == 25600 && g:values[255] == 255]=])
bench('copy_reverse', [=[let g:values = range(0, 25599)]=],
  [=[let g:copy = reverse(copy(g:values))]=], [=[len(g:copy) == 25600 && g:copy[0] == 25599]=])
bench('list_extend', [=[let g:values = range(0, 25599)]=],
  [=[let g:copy = extend([], g:values)]=], [=[len(g:copy) == 25600 && g:copy[-1] == 25599]=])
bench('list_slice', [=[let g:values = range(0, 25599)]=],
  [=[let g:copy = g:values[200:25000]]=], [=[len(g:copy) == 24801 && g:copy[0] == 200]=])
bench('dict_copy', [=[let g:values = {}
for i in range(1, 10000)
 let g:values['key_' . i] = i
endfor]=], [=[let g:copy = copy(g:values)]=], [=[len(g:copy) == 10000 && g:copy.key_10000 == 10000]=])
if vim.env.REOVIM_REPORT then
  vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
else
  io.stdout:write(vim.json.encode(report), '\n')
end
vim.cmd('qa!')
