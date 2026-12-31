local uv = require('luv')

local function inspect(name, submit)
  local request
  local result
  request = assert(submit(function(...)
    assert(select(1, ...) == nil, select(1, ...))
    local kind
    if type(request) == 'userdata' then
      local ok, value = pcall(request.get_type, request)
      kind = ok and value or 'invalid'
    else
      kind = tostring(request)
    end
    result = { kind, select('#', ...) }
  end))
  assert(vim.wait(2000, function() return result ~= nil end, 1))
  io.stdout:write(('%s %s %d\n'):format(name, result[1], result[2]))
end

inspect('stat', function(cb) return uv.fs_stat(assert(uv.cwd()), cb) end)
inspect('addrinfo', function(cb) return uv.getaddrinfo('127.0.0.1', '80', { numerichost = true }, cb) end)
inspect('nameinfo', function(cb) return uv.getnameinfo({ ip = '127.0.0.1', port = 80 }, cb) end)
inspect('random', function(cb) return uv.random(8, nil, cb) end)
