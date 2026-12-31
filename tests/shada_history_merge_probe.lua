-- Merge native and serialized histories in timestamp order using :rshada and :wshada.
local results, file = {}, vim.fn.tempname()
local types = { ':', '/', '=', '@', '>' }
local function payload(kind, text, sep)
  local str = string.char(0xc4, #text) .. text
  return (sep and string.char(0x93, kind) .. str .. string.char(sep))
    or string.char(0x92, kind) .. str
end
local function write(entries)
  local f = assert(io.open(file, 'wb'))
  for _, e in ipairs(entries) do
    local raw = payload(e[1], e[2], e[4])
    f:write(vim.mpack.encode(4), vim.mpack.encode(e[3]), vim.mpack.encode(#raw), raw)
  end
  f:close()
end
local function snapshot(label)
  for _, kind in ipairs(types) do
    local items = {}
    for i = 1, vim.o.history do
      local x = vim.fn.histget(kind, -i)
      if x ~= '' then
        items[#items + 1] = x
      end
    end
    results[#results + 1] = { label, kind, items }
  end
end
vim.o.history = 4
local entries = {}
for i = 0, 4 do
  for _, v in ipairs({
    { 'one', 9 },
    { 'two', 3 },
    { 'one', 2 },
    { 'three', 7 },
    { 'two', 6 },
    { 'four', 11 },
    { 'five', 12 },
    { 'tie', 12 },
  }) do
    entries[#entries + 1] = { i, v[1], v[2], i == 1 and 47 or nil }
  end
end
write(entries)
vim.cmd.rshada({ args = { file }, bang = true })
snapshot('disk order and duplicates')
for _, name in ipairs(types) do
  vim.fn.histadd(name, 'current')
  vim.fn.histadd(name, 'two')
end
vim.cmd.rshada({ args = { file } })
snapshot('merge current history')
vim.cmd.wshada({ args = { file } })
for _, name in ipairs(types) do
  vim.fn.histdel(name)
end
vim.cmd.rshada({ args = { file }, bang = true })
snapshot('serialized round trip')
vim.o.history = 1
vim.cmd.rshada({ args = { file }, bang = true })
snapshot('single entry bound')
vim.o.shadafile = 'NONE'
vim.fn.delete(file)
vim.fn.writefile({ vim.json.encode(results) }, assert(vim.env.REOVIM_REPORT))
