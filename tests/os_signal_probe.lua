local ffi = require('ffi')
ffi.cdef[[
void signal_reject_deadly(void);
void signal_accept_deadly(void);
void signal_start(void);
void signal_stop(void);
]]
local rows, events = {}, {}
local function row(...) rows[#rows + 1] = { ... } end
local function signal(name) assert(vim.uv.kill(vim.fn.getpid(), name) == 0) end
local function wait_for(name)
  signal(name)
  assert(vim.wait(1500, function() return events[#events] == name:upper() end))
  row('autocmd', name, unpack(events))
end
local C = ffi.C
C.signal_reject_deadly()
C.signal_reject_deadly()
if ffi.os ~= 'Windows' then
  vim.api.nvim_create_autocmd('Signal', { callback = function(a) events[#events + 1] = a.match end })
  for _, name in ipairs({ 'sigterm', 'sighup', 'sigint', 'sigquit', 'sigpipe' }) do
    signal(name)
    vim.wait(20)
    row('rejected or ignored', name, #events, vim.v.dying)
  end
  wait_for('sigusr1')
  wait_for('sigwinch')
  C.signal_stop()
  C.signal_start()
  wait_for('sigusr1')
  wait_for('sigwinch')
  vim.cmd.edit('owned-signal-buffer')
  vim.bo.swapfile = false
  for _, enabled in ipairs({ false, true }) do
    vim.o.autowriteall = enabled
    vim.api.nvim_buf_set_lines(0, 0, -1, true, { 'signal-save-' .. tostring(enabled) })
    signal('sigtstp')
    vim.wait(100)
    local readable = vim.fn.filereadable('owned-signal-buffer') == 1
    row('suspend', enabled, readable, readable and vim.fn.readfile('owned-signal-buffer')[1] or '')
  end
end
C.signal_accept_deadly()
C.signal_accept_deadly()
row('accepted', vim.v.dying)
if ffi.os ~= 'Windows' then
  for _, name in ipairs({ 'sighup', 'sigint', 'sigterm', 'sigquit' }) do
    for _, awa in ipairs({ false, true }) do
      local temp = vim.fn.tempname()
      assert(vim.uv.fs_mkdir(temp, 448))
      local child = vim.system({ vim.v.progpath, '--headless', '-u', 'NONE', '-i', 'NONE',
        '-c', 'set noswapfile ' .. (awa and 'autowriteall' or 'noautowriteall'),
        '-c', 'edit owned.txt', '-c', 'call setline(1, "private text")',
        '-c', 'autocmd VimLeavePre * call writefile([string(v:dying)], "dying.txt")',
        '-c', ("lua vim.defer_fn(function() vim.uv.kill(vim.uv.os_getpid(), '%s') end, 5)"):format(name),
      }, { cwd = temp, text = true }):wait(2000)
      local wrote = vim.fn.filereadable(temp .. '/owned.txt') == 1
      assert(child.code == 1 and child.stderr:find("Nvim: Finished.", 1, true), vim.inspect(child))
      if not wrote then assert(child.stderr:find("Caught deadly signal '" .. name:upper() .. "'", 1, true)) end
      assert(wrote == (awa and (name == 'sighup' or name == 'sigquit')), vim.inspect({name, awa, wrote, child}))
      row('deadly', name, awa, child.code, child.stderr, wrote, vim.fn.readfile(temp .. '/dying.txt')[1])
      assert(vim.fn.delete(temp, 'rf') == 0)
    end
  end
end
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
vim.cmd('qa!')
