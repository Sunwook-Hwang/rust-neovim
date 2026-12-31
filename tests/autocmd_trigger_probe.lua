-- Editor-level trigger scenarios for the removed TriggerHost callbacks: `now` and
-- `check_timestamps` (FocusGained re-checks changed files at most every 2 s) and
-- `resume_handler` (VimResume is queued and runs from the event loop). The same script runs
-- on the C and the Rust editor.
local P = dofile(os.getenv('REOVIM_CONTRACT_PRELUDE'))
local ffi = require('ffi')
ffi.cdef([[void do_autocmd_focusgained(bool);void may_trigger_vim_suspend_resume(bool);]])
local function focus(gained) ffi.C.do_autocmd_focusgained(gained) end
local function suspend(value) ffi.C.may_trigger_vim_suspend_resume(value) end
jit.off(focus, true); jit.off(suspend, true)
local function add(events)
  vim.api.nvim_create_autocmd(events, { group = P.group, callback = function(args)
    P.trace(args.event, vim.fn.fnamemodify(args.file, ':t'), vim.v.fcs_reason)
    if args.event == 'FileChangedShell' then vim.v.fcs_choice = 'reload' end
  end })
end
-- check_timestamps through FocusGained: a file changed on disk is noticed once.
vim.fn.writefile({ 'one' }, 'watched.txt')
vim.cmd('edit watched.txt')
P.record('focus reload', function()
  P.reset(); add({ 'FocusGained', 'FocusLost', 'FileChangedShell', 'FileChangedShellPost' })
  vim.fn.writefile({ 'two', 'lines' }, 'watched.txt')
  vim.uv.fs_utime('watched.txt', os.time() + 10, os.time() + 10)
  focus(true)
  local first = { vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.g.trace }
  vim.fn.writefile({ 'three' }, 'watched.txt')
  vim.uv.fs_utime('watched.txt', os.time() + 20, os.time() + 20)
  focus(true) -- within 2 s of the last check: no new timestamp check
  local second = { vim.api.nvim_buf_get_lines(0, 0, -1, false), #vim.g.trace }
  focus(false)
  return { first, second, vim.api.nvim_buf_get_lines(0, 0, -1, false) }
end)
P.record('focus checktime', function()
  P.reset(); add({ 'FileChangedShell' })
  return { P.ex('checktime'), vim.api.nvim_buf_get_lines(0, 0, -1, false) }
end)
-- resume_handler: VimResume is deferred to the event loop; VimSuspend runs at once.
vim.cmd('enew!')
P.record('resume without suspend', function()
  P.reset(); add({ 'VimSuspend', 'VimResume' }); suspend(false); return #vim.g.trace
end)
for cycle = 1, 3 do
  P.record('suspend-resume ' .. cycle, function()
    P.reset(); add({ 'VimSuspend', 'VimResume' })
    suspend(true); suspend(true)
    local before = vim.deepcopy(vim.g.trace)
    suspend(false); suspend(false)
    local queued = #vim.g.trace
    local ok = vim.wait(2000, function() return #vim.g.trace >= 2 end, 5)
    return { before, queued, ok }
  end)
end
P.finish()
