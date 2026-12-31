-- Compare payload bytes and length boundaries while omitting volatile write timestamps.
local out, file = {}, vim.fn.tempname()
local function records()
  local f = assert(io.open(file, 'rb'))
  local s = f:read('*a')
  f:close()
  local unpack = vim.mpack.Unpacker()
  local i = 1
  local result = {}
  while i <= #s do
    local kind, stamp, n
    kind, i = unpack(s, i)
    stamp, i = unpack(s, i)
    n, i = unpack(s, i)
    local data = s:sub(i, i + n - 1)
    i = i + n
    if kind == 4 or kind == 5 or kind == 6 then
      result[#result + 1] =
        { kind, n, vim.fn.sha256((data:gsub('.', function(c)
          return ('%02x'):format(c:byte())
        end))) }
    end
  end
  return result
end
vim.o.shada = "'0,<100,s128,!,/0,:0"
for i, n in ipairs({ 0, 1, 15, 16, 31, 32, 127, 128, 254, 255, 256, 4095, 4096, 65534, 65535, 65536 }) do
  vim.fn.setreg('a', { string.rep('x', n), 'tail' }, i % 2 == 0 and 'V' or 'v')
  vim.cmd.wshada({ args = { file }, bang = true })
  out[#out + 1] = { n, records() }
end
vim.g.SHADA_TYPES = { true, -1, -128, -32769, 'value', { key = 'value' } }
vim.cmd([[let g:SHADA_BLOB = 0z410042]])
vim.cmd.wshada({ args = { file }, bang = true })
out[#out + 1] = { 'typed variables', records() }
vim.o.shada = "'0,<100,s1,!,/0,:0"
vim.cmd.wshada({ args = { file }, bang = true })
out[#out + 1] = { 'size limit', records() }
local ctx = vim.api.nvim_get_context({ types = { 'regs', 'jumps', 'bufs', 'gvars' } })
for _, name in ipairs({ 'regs', 'jumps', 'bufs', 'gvars' }) do
  local values = vim.fn.msgpackparse(ctx[name])
  local summary = {}
  for i = 1, #values, 4 do
    local k, n, body = values[i], values[i + 2], values[i + 3]
    if k == 5 then
      summary[#summary + 1] = { k, n, body.n, #body.rc }
    elseif k == 6 and type(body[1]) == 'string' and body[1]:match('^SHADA_') then
      summary[#summary + 1] = { k, n, body[1] }
    elseif k == 9 then
      summary[#summary + 1] = { k, #body }
    elseif k == 8 then
      summary[#summary + 1] = { k, body.l or 1 }
    end
  end
  out[#out + 1] = { name, summary }
end
vim.o.shadafile = 'NONE'
vim.fn.delete(file)
vim.fn.writefile({ vim.json.encode(out) }, assert(vim.env.REOVIM_REPORT))
