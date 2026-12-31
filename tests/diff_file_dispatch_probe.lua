-- Observe the temporary inputs, editor option restoration and external-program fallback.
local api = vim.api
local rows, paths, mode = {}, {}, 'valid'
local function encoded(path)
  local f = assert(io.open(path, 'rb'))
  local bytes = f:read('*a')
  f:close()
  return (bytes:gsub('.', function(c) return string.format('%02x', c:byte()) end))
end
_G.diff_probe_expr = function()
  local a, b, out = vim.v.fname_in, vim.v.fname_new, vim.v.fname_out
  local old, new = encoded(a), encoded(b)
  rows[#rows+1] = { mode, old, new }
  paths[#paths+1] = {a,b,out}
  if mode == 'missing' then return end
  vim.fn.writefile(mode == 'invalid' and {'unknown'} or {'1c1'}, out)
end
vim.o.diffopt = 'internal,filler'
vim.o.diffexpr = 'v:lua.diff_probe_expr()'
api.nvim_buf_set_lines(0,0,-1,false,{'before','a\0b','end'})
vim.bo.fileformat = 'dos'
local left = api.nvim_get_current_buf()
vim.cmd.diffthis()
vim.cmd.vnew()
api.nvim_buf_set_lines(0,0,-1,false,{'after','a\0b','end'})
local right = api.nvim_get_current_buf()
vim.cmd.diffthis()
for _, scenario in ipairs({'valid','invalid','missing','valid'}) do
  mode = scenario
  paths = {}
  vim.v.errmsg = ''
  local ok, err = pcall(vim.cmd.diffupdate)
  rows[#rows+1] = { mode, ok, tostring(err):match('E%d+') or '', vim.v.errmsg:match('E%d+') or '',
    api.nvim_get_option_value('fileformat',{buf=left}), api.nvim_get_option_value('fileformat',{buf=right}) }
  for _, files in ipairs(paths) do
    rows[#rows+1] = { 'released', vim.fn.filereadable(files[1]),vim.fn.filereadable(files[2]),vim.fn.filereadable(files[3]) }
  end
end
vim.o.diffexpr = ''
vim.env.DIFF_OPTIONS = 'unused'
for _, flags in ipairs({'filler','filler,icase,iwhite','filler,iwhiteall,iblank','internal,filler'}) do
  vim.o.diffopt = flags
  vim.cmd.diffupdate()
  rows[#rows+1] = { flags, vim.env.DIFF_OPTIONS or '', vim.fn.synIDattr(vim.fn.diff_hlID(1,1),'name') }
end
vim.fn.writefile({vim.json.encode(rows)}, assert(vim.env.REOVIM_REPORT))
