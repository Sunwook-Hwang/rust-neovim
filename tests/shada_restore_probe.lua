-- Restore forced and timestamp-ordered state and inspect cross-window jump and local mark positions.
local out, dir = {}, vim.fn.tempname()
vim.fn.mkdir(dir, 'p')
local doc = dir .. '/doc'
local state = dir .. '/state'
vim.fn.writefile({ 'a', 'b', 'c', 'd' }, doc)
vim.cmd.edit(vim.fn.fnameescape(doc))
vim.cmd.split()
vim.o.shada = "'8,!,%,<4,s10,:6"
local buffer = vim.api.nvim_get_current_buf()
local f = assert(io.open(state, 'wb'))
for _, r in ipairs({
  { 6, { 'SHADA_RESTORE', 29 } },
  { 5, { n = 122, rc = { 'disk' }, rt = 1 } },
  { 4, { 0, 'from-disk' } },
  { 7, { n = 65, f = doc, l = 2, c = 0 } },
  { 8, { f = doc, l = 3, c = 0 } },
  { 10, { n = 98, f = doc, l = 3, c = 0 } },
  { 11, { f = doc, l = 4, c = 0 } },
  { 9, { { f = doc, l = 2 } } },
  { 2, { sp = 'restored', su = true, sh = true } },
  { 3, { 'replaced' } },
  { 4, { 27, 'ignored' } },
  { 5, { n = 97, rc = { 'skip' }, rt = 78 } },
}) do
  local s = vim.mpack.encode(r[2])
  f:write(vim.mpack.encode(r[1]), vim.mpack.encode(100), vim.mpack.encode(#s), s)
end
f:close()
local function inspect(label)
  local old = {}
  for _, p in ipairs(vim.v.oldfiles) do
    old[#old + 1] = p:match('[^/\\]+$')
  end
  local jumps = {}
  for _, j in ipairs(vim.fn.getjumplist()[1]) do
    jumps[#jumps + 1] = { j.lnum, j.col }
  end
  local changes = {}
  for _, j in ipairs(vim.fn.getchangelist(buffer)[1]) do
    changes[#changes + 1] = { j.lnum, j.col }
  end
  out[#out + 1] = {
    label,
    vim.g.SHADA_RESTORE,
    vim.fn.getreg('z'),
    vim.fn.getreg('/'),
    vim.fn.histget(':', -1),
    vim.api.nvim_buf_get_mark(buffer, 'b'),
    vim.fn.getpos("'A")[2],
    jumps,
    changes,
    old,
  }
end
vim.fn.setreg('z', 'newer')
vim.fn.setreg('/', 'newer')
vim.cmd.rshada({ args = { state } })
inspect('merge')
vim.cmd.rshada({ args = { state }, bang = true })
inspect('forced')
vim.cmd.rshada({ args = { state }, bang = true })
inspect('repeat')
vim.o.shadafile = 'NONE'
vim.fn.delete(dir, 'rf')
vim.fn.writefile({ vim.json.encode(out) }, assert(vim.env.REOVIM_REPORT))
