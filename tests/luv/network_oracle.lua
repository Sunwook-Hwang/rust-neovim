local uv = require('luv')

local function row(label, ok, value, name)
  if not ok then
    value = tostring(value):gsub('^.*:%d+: ', '')
  end
  io.stdout:write(('%s %s %s %s\n'):format(label, tostring(ok), tostring(value), tostring(name)))
end

for _, family in ipairs({ '2', 'inet\0suffix' }) do
  local socket = assert(uv.new_tcp(family))
  assert(type(socket:fileno()) == 'number')
  socket:close()
end
io.stdout:write('tcp constructor converts numeric strings and C family names\n')

local tcp = assert(uv.new_tcp())
row('tcp-invalid', pcall(uv.tcp_bind, tcp, 'not-an-ip', 0))
tcp:close()

local receiver, sender = assert(uv.new_udp()), assert(uv.new_udp())
assert(receiver:bind('127.0.0.1', 0))
local destination = receiver:getsockname()
row('udp-no-port', pcall(uv.udp_try_send, sender, 'x', '127.0.0.1', nil))
row('udp-invalid', pcall(uv.udp_try_send, sender, 'x', 'not-an-ip', 123))
local payloads, received_flags = {}, {}
receiver:recv_start(function(err, bytes, _, flags)
  assert(not err, err)
  if bytes then
    payloads[#payloads + 1] = bytes
    received_flags[#received_flags + 1] = next(flags) == nil
  end
end)
local sent_callback
local status = assert(sender:send({ 'a', '\0b' }, destination.ip, destination.port, function(...)
  sent_callback = select('#', ...) == 1 and select(1, ...) == nil
end))
assert(vim.wait(1000, function() return #payloads == 1 and sent_callback ~= nil end, 1))
io.stdout:write(('udp-vector %d %s %s %s\n'):format(status, tostring(payloads[1] == 'a\0b'), tostring(sent_callback), tostring(received_flags[1])))

local batch = assert(sender:try_send2({
  { data = { 'ab', '\0c' }, addr = destination },
  { data = 'xyz', addr = destination },
}, {}))
assert(vim.wait(1000, function() return #payloads == 3 end, 1))
io.stdout:write(('udp-batch %d %s %s\n'):format(batch, tostring(payloads[2] == 'ab\0c'), tostring(payloads[3] == 'xyz')))
receiver:close()
sender:close()
