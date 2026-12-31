local ffi = require('ffi')
ffi.cdef[[
void *buflist_findnr(int);
bool diff_mode_buf(void *);
]]
local api = vim.api
local rows = {}
local buffers = {}
local function buffer()
  local b = api.nvim_create_buf(true, false)
  api.nvim_buf_set_lines(b, 0, -1, false, { 'common', tostring(#buffers), 'end' })
  buffers[#buffers + 1] = b
  return b
end
local function show(b)
  api.nvim_win_set_buf(0, b)
  vim.cmd.diffthis()
end
local function snap(label)
  local state = {}
  for _, b in ipairs(buffers) do
    local ptr = ffi.C.buflist_findnr(b)
    state[#state + 1] = ptr ~= nil and ffi.C.diff_mode_buf(ptr) and 1 or 0
  end
  rows[#rows + 1] = { label, state }
end
vim.o.hidden = true
vim.o.diffopt = 'internal,filler,linematch:60'
local first = api.nvim_get_current_tabpage()
local shared = buffer()
show(shared)
vim.cmd.split()
show(shared)
vim.cmd.diffoff()
snap('another window retains the slot')
vim.cmd.tabnew()
local second = api.nvim_get_current_tabpage()
show(shared)
vim.cmd.new()
show(buffer())
api.nvim_set_current_tabpage(first)
vim.cmd('diffoff!')
snap('other tab retains shared buffer')
api.nvim_set_current_tabpage(second)
vim.cmd('bwipeout! ' .. shared)
snap('wipe shared buffer')
vim.cmd('diffoff!')
snap('clear second tab')
vim.cmd.tabnew()
local slots = {}
for i = 1, 8 do
  slots[i] = buffer()
  show(slots[i])
  snap('register ' .. i)
end
local extra = buffer()
local ok, err = pcall(show, extra)
assert(not ok and tostring(err):find('E96:', 1, true), tostring(err))
snap('ninth buffer rejected')
vim.cmd('bwipeout! ' .. slots[4])
show(extra)
snap('reuse a vacant slot')
vim.cmd('diffoff!')
snap('clear sparse slots')
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
