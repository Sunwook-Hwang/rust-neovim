-- Round-trip a stream containing newer, older and duplicate records and inspect merge choices.
local results, dir = {}, vim.fn.tempname()
vim.fn.mkdir(dir, 'p')
local file = dir .. '/state'
local doc = dir .. '/document'
vim.fn.writefile({ 'a', 'b', 'c' }, doc)
vim.cmd.edit(vim.fn.fnameescape(doc))
vim.o.shada = "'10,<6,s64,!,/4,:4"
local function frame(k, stamp, v)
  local value = vim.mpack.encode(v)
  return vim.mpack.encode(k) .. vim.mpack.encode(stamp) .. vim.mpack.encode(#value) .. value
end
local function seed()
  local f = assert(io.open(file, 'wb'))
  for _, record in ipairs({
    { 6, 1, { 'SHADA_DUP', 'disk' } },
    { 6, 2, { 'SHADA_DISK', 'alone' } },
    { 40, 5, { 'unknown', 32 } },
    { 5, 1, { n = 97, rc = { 'early' } } },
    { 5, 2147483648, { n = 97, rc = { 'future' } } },
    { 5, 42, { n = 43 + 100, rc = { 'unrecognized' } } },
    { 7, 10, { n = 48, f = doc, l = 2 } },
    { 7, 9, { n = 49, f = doc, l = 3 } },
    { 7, 10, { n = 50, f = doc, l = 2 } },
    { 8, 12, { f = doc, l = 2, c = 2 } },
    { 8, 13, { f = doc, l = 2, c = 2 } },
    { 8, 10, { f = doc, l = 1 } },
    { 10, 14, { n = 97, f = doc, l = 2 } },
    { 10, 15, { n = 117 + 30, f = doc, l = 2 } },
    { 11, 14, { f = doc, l = 2 } },
    { 11, 14, { f = doc, l = 2 } },
    { 4, 7, { 0, 'first' } },
    { 4, 11, { 0, 'second' } },
    { 4, 8, { 0, 'first' } },
    { 4, 2, { 27, 'unknown history' } },
  }) do
    f:write(frame(unpack(record)))
  end
  f:close()
end
seed()
vim.g.SHADA_DUP = 'editor'
vim.fn.setreg('a', 'editor')
vim.cmd.wshada({ args = { file } })
local f = assert(io.open(file, 'rb'))
local raw = f:read('*a')
f:close()
local unpacker = vim.mpack.Unpacker()
local i = 1
while i <= #raw do
  local k, stamp, n
  k, i = unpacker(raw, i)
  stamp, i = unpacker(raw, i)
  n, i = unpacker(raw, i)
  local v = vim.mpack.decode(raw:sub(i, i + n - 1))
  i = i + n
  if k ~= 1 then
    if v.f then
      v.f = v.f:match('[^/\\]+$')
    end
    results[#results + 1] = { k, stamp < 2147483648 and stamp > 1000 and 1000 or stamp, v }
  end
end
vim.o.shadafile = 'NONE'
vim.fn.delete(dir, 'rf')
vim.fn.writefile({ vim.json.encode(results) }, assert(vim.env.REOVIM_REPORT))
