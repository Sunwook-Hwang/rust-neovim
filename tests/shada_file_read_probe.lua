-- Read the same ShaDa streams through :rshada, its default filename, and explicitly named files.
local results = {}
local path = vim.fn.tempname()
local function command(cmd)
  local ok, value = pcall(vim.api.nvim_command, cmd)
  return { ok, ok and '' or (tostring(value):gsub(vim.pesc(path), 'FILE')) }
end
local function read(label, data)
  local f = assert(io.open(path, 'wb'))
  assert(f:write(data))
  f:close()
  results[#results + 1] = { label, command('rshada! ' .. vim.fn.fnameescape(path)) }
end
local char = string.char
local widths = { 1, 2, 4, 8 }
for i, n in ipairs(widths) do
  local function number(x)
    return char(0xcb + i) .. string.rep('\0', n - 1) .. char(x)
  end
  read('header width ' .. n, number(1) .. number(123) .. number(0))
  for j = 0, n - 1 do
    read(('incomplete width %d bytes %d'):format(n, j), char(0xcb + i) .. string.rep('\0', j))
  end
end
for i, payload in ipairs({
  '',
  char(1, 0, 0),
  char(1, 0),
  char(1, 0, 3),
  char(1, 0, 3, 1, 2),
  char(255),
  char(1, 255),
  char(1, 0, 255),
  char(1, 0, 0, 255),
  char(1, 0, 0, 2, 0, 1, 0x80),
  char(1, 0, 0, 128, 0, 0),
}) do
  read('frame ' .. i, payload)
end
vim.fn.delete(path)
results[#results + 1] = { 'missing', command('rshada ' .. vim.fn.fnameescape(path)) }
vim.o.shadafile = 'NONE'
results[#results + 1] = { 'disabled', command('rshada') }
vim.o.shadafile = path
vim.o.shada = "!,'20,<5,s2"
vim.g.SD_READ_PROBE = 'explicit shadafile'
assert(command('wshada!')[1])
vim.g.SD_READ_PROBE = nil
results[#results + 1] = { 'shadafile option', command('rshada!'), vim.g.SD_READ_PROBE }
vim.o.shadafile = ''
vim.env.SHADA_READ_PROBE_PATH = path
vim.o.shada = "!,'20,<5,s2,n$SHADA_READ_PROBE_PATH"
vim.g.SD_READ_PROBE = 'expanded filename'
assert(command('wshada!')[1])
vim.g.SD_READ_PROBE = nil
results[#results + 1] = { 'expanded n option', command('rshada!'), vim.g.SD_READ_PROBE }
vim.o.shadafile = 'NONE'
vim.fn.delete(path)
vim.fn.writefile({ vim.json.encode(results) }, assert(vim.env.REOVIM_REPORT))
