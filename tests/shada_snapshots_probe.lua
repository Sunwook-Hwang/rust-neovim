-- Inspect the actual records emitted by :wshada and their restored marks and registers.
local results, directory = {}, vim.fn.tempname()
vim.fn.mkdir(directory, 'p')
local file = directory .. '/state'
local function edit(name)
  local path = directory .. '/' .. name
  vim.fn.writefile({ 'first', 'second', 'third' }, path)
  vim.cmd.edit(vim.fn.fnameescape(path))
end
local function basename(path)
  return path:match('[^/\\]+$')
end
local function contents()
  local f = assert(io.open(file, 'rb'))
  local bytes = assert(f:read('*a'))
  f:close()
  local unpack = vim.mpack.Unpacker()
  local i = 1
  local records = {}
  while i <= #bytes do
    local k, v, len
    k, i = unpack(bytes, i)
    _, i = unpack(bytes, i)
    len, i = unpack(bytes, i)
    if len > 0 then
      v = vim.mpack.decode(bytes:sub(i, i + len - 1))
    end
    i = i + len
    if k == 2 or k == 3 or k == 5 or k == 6 or k == 7 or k == 8 or k == 9 or k == 10 or k == 11 then
      if k == 9 then
        for _, b in ipairs(v) do
          b.f = basename(b.f)
        end
      elseif type(v) == 'table' and v.f then
        v.f = basename(v.f)
      end
      records[#records + 1] = { k, v }
    end
  end
  return records
end
vim.o.shada = "'30,<5,s10,!,%,h,r" .. directory .. '/ignore'
edit('keep-a')
vim.cmd.normal({ '2GmAmagG', bang = true })
vim.fn.setreg('a', { 'alpha', 'beta' }, 'V')
vim.fn.setreg('b', { 'xx', 'y' }, '\0224')
vim.g.SHADA_SAMPLE = { 7, 'stored' }
vim.g.ShadaSession = 'session'
vim.cmd.normal({ '/first/e+1' .. string.char(13), bang = true })
vim.cmd([[silent %s/first/start/]])
vim.cmd.write()
edit('ignore-z')
vim.cmd.normal({ '3GmB', bang = true })
edit('keep-c')
vim.cmd.normal({ '2GmC', bang = true })
local listed = vim.api.nvim_create_buf(false, true)
vim.api.nvim_buf_set_name(listed, directory .. '/unlisted')
vim.cmd.wshada({ args = { file }, bang = true })
results[#results + 1] = { 'selected', contents() }
vim.o.shada = "'30,<1,s10,!,%1,h,r" .. directory .. '/ignore'
vim.cmd.wshada({ args = { file }, bang = true })
results[#results + 1] = { 'bounded', contents() }
vim.fn.setreg('a', 'replace')
vim.cmd.delmarks('AC')
vim.cmd.rshada({ args = { file }, bang = true })
for _, m in ipairs({ 'A', 'C' }) do
  local p = vim.api.nvim_get_mark(m, {})
  results[#results + 1] = { m, p[1], p[2], basename(p[4]) }
end
vim.o.shadafile = 'NONE'
vim.fn.delete(directory, 'rf')
vim.fn.writefile({ vim.json.encode(results) }, assert(vim.env.REOVIM_REPORT))
