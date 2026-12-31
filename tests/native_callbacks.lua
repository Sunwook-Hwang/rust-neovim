-- Native (Rust) editor callbacks: autocmds and buffer listeners registered through
-- crate::script::native, driven by the test-only `vim._rvi_selftest` hook.
-- Needs an rvi built with `--features reovim-core/selftest`; run via
-- tests/run_script_tests.py. Prints `PASS n/n` and exits 0, or `FAIL ...` and 1.
local st = vim._rvi_selftest
local results, failed = {}, 0

local function check(name, got, want)
  if got == want then
    results[#results + 1] = 'ok   ' .. name
  else
    failed = failed + 1
    results[#results + 1] = ('FAIL %s\n  got:  %s\n  want: %s'):format(name, vim.inspect(got), vim.inspect(want))
  end
end

local function log()
  return st('log')
end

assert(st, 'vim._rvi_selftest missing: build with --features reovim-core/selftest')
local body_ok, body_err = pcall(function()
local live0 = tonumber(st('live'))

-- 1. Native autocmd sees the same fields as a Lua callback table.
local id = tonumber(st('native_autocmd User NativeA'))
check('autocmd id is an integer', type(id), 'number')
vim.api.nvim_exec_autocmds('User', { pattern = 'NativeA', data = { x = 1 } })
check('autocmd fired with match and data', log(), 'autocmd User match=NativeA buf=1 data=Dict([("x", Int(1))])')
local info = vim.api.nvim_get_autocmds({ id = id })[1]
check('get_autocmds sees the native autocmd', info and info.event, 'User')
check('native callback is not exposed to Lua', info and info.callback, nil)

-- 2. Panic inside a native autocmd: reported, autocmd deleted, editor alive.
local pid = tonumber(st('native_autocmd_panic User NativeP'))
vim.v.errmsg = ''
local ok = pcall(vim.api.nvim_exec_autocmds, 'User', { pattern = 'NativeP' })
check('exec after panic returns normally', ok, true)
check('panic reported once', vim.v.errmsg, 'Native callback: panic: selftest panic')
check('panic logged once', log(), 'autocmd User match=NativeP buf=1 data=Nil')
check('panicking autocmd deleted', #vim.api.nvim_get_autocmds({ id = pid }), 0)
vim.api.nvim_exec_autocmds('User', { pattern = 'NativeP' })
check('not called again', log(), '')

-- 3. Native buffer listener: on_lines / on_bytes / on_changedtick / on_detach.
local buf = vim.api.nvim_create_buf(true, false)
vim.api.nvim_set_current_buf(buf)
check('attach', st('native_attach ' .. buf), 'true')
vim.api.nvim_buf_set_lines(buf, 0, -1, false, { 'a', 'b' })
local events = log()
check('lines event', events:match('lines buf=%d+ %d+ %d+ %d+'), ('lines buf=%d 0 1 2'):format(buf))
check('bytes event', events:find('bytes buf=' .. buf, 1, true) ~= nil, true)
vim.cmd('silent! bwipeout! ' .. buf)
check('detach on wipeout', log(), 'detach buf=' .. buf)

-- 4. Panic in a buffer listener: reported, listener detached, edits keep working.
local buf2 = vim.api.nvim_create_buf(true, false)
check('attach panicking listener', st('native_attach_panic ' .. buf2), 'true')
vim.v.errmsg = ''
-- Inside an API call the report becomes the call's error, as for a Lua on_lines error.
local set_ok, set_err = pcall(vim.api.nvim_buf_set_lines, buf2, 0, -1, false, { 'x' })
check('listener panic surfaces as the API error', set_ok, false)
check('listener panic message', tostring(set_err):match('Native callback: panic: selftest panic') ~= nil, true)
check('panicking listener called once', select(2, log():gsub('\n', '')) + 1, 1)
vim.api.nvim_buf_set_lines(buf2, 0, -1, false, { 'y' })
check('detached after panic', log(), '')
check('buffer still edited', vim.api.nvim_buf_get_lines(buf2, 0, -1, false)[1], 'y')

-- 5. Invalid buffer: attach fails and frees the handle.
check('attach to invalid buffer', st('native_attach 99999'), 'false')

-- 6. No leaked handles once everything is gone.
vim.api.nvim_del_autocmd(id)
vim.cmd('silent! bwipeout! ' .. buf2)
log()
check('no leaked native handles', tonumber(st('live')), live0)

end)
if not body_ok then
  check('test body raised no error', body_err, nil)
end

for _, line in ipairs(results) do
  io.stdout:write(line, '\n')
end
io.stdout:write(failed == 0 and ('PASS %d/%d\n'):format(#results, #results) or ('FAIL %d/%d\n'):format(failed, #results))
vim.cmd(failed == 0 and 'qa!' or 'cq!')
