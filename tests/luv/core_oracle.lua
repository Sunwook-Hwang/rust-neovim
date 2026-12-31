-- Execute against the C binding and the Rust candidate with a clean editor.
local ffi = require('ffi')
local uv = require('luv')
assert(rawequal(uv, vim.uv) and rawequal(uv, vim.loop))

local context = debug.getregistry().luv_context
assert(type(context) == 'userdata')
local thread = coroutine.create(function()
  assert(rawequal(debug.getregistry().luv_context, context))
  assert(rawequal(require('luv'), uv))
end)
assert(coroutine.resume(thread))

-- Inspect symbol availability without calling any function through its placeholder type.
local ffi_symbols = {
  'luaopen_luv',
  'luv_cfcpcall',
  'luv_cfpcall',
  'luv_context',
  'luv_loop',
  'luv_set_callback',
  'luv_set_cthread',
  'luv_set_loop',
  'luv_set_thread',
  'luv_set_thread_cb',
  'luv_stack_dump',
  'luv_state',
  'luv_tty_get_vterm_state',
  'luv_tty_set_vterm_state',
}
for _, name in ipairs(ffi_symbols) do
  ffi.cdef('extern void ' .. name .. '(void);')
  assert(ffi.C[name], name)
end

local event = assert(uv.new_fs_event())
assert(getmetatable(event) == debug.getregistry().uv_fs_event)
assert(type(event.start) == 'function' and type(event.close) == 'function')
assert(not event:is_active() and not event:is_closing() and event:has_ref())
assert(tostring(event):match('^uv_fs_event_t: 0x%x+$'))

local walked = 0
local walk_thread = coroutine.create(function()
  uv.walk(function(handle)
    if handle == event then
      walked = walked + 1
      assert(vim.in_fast_event())
    end
  end)
end)
assert(coroutine.resume(walk_thread))
assert(walked == 1)
local callable = setmetatable({}, { __call = function() end })
local valid, message = pcall(uv.walk, callable)
assert(not valid and message:find('function expected', 1, true), message)

local weak = setmetatable({ event }, { __mode = 'v' })
local closed = false
assert(select('#', event:close(function(...)
  assert(select('#', ...) == 0)
  assert(vim.in_fast_event() and weak[1]:is_closing())
  closed = true
end)) == 0)
event = nil
collectgarbage('collect')
assert(weak[1] and not closed)
assert(vim.wait(1000, function() return closed end, 1))
collectgarbage('collect')
assert(weak[1] == nil)

io.stdout:write('luv common identity, callback and close contract passed\n')
