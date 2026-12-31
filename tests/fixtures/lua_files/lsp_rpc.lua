-- What a server sends: pieces, headers, broken messages, its end, and who sees the diagnostics it publishes.
vim.o.swapfile = false
local uv = vim.uv
local function clean(e)
  return (tostring(e):gsub('0x%x+', '0x'):gsub('^%S*/lua/', ''))
end
local function frame(m, pad)
  local b = type(m) == 'string' and m or vim.json.encode(m)
  if pad then
    b = b:sub(1, -2) .. (' '):rep(pad) .. b:sub(-1)
  end
  return ('Content-Length: %d\r\n\r\n%s'):format(#b, b)
end
local BIG = 40000
local number = 0
-- A server in this editor: `parts` are written one by one, each in its own turn of the loop.
local function serve(on_request)
  number = number + 1
  local path = number .. '.sock' -- in the working directory: the length of the name of a socket has a limit
  local S = { got = {} }
  local p = assert(uv.new_pipe(false))
  assert(p:bind(path))
  p:listen(8, function()
    local c = assert(uv.new_pipe(false))
    p:accept(c)
    S.conn = c
    local buf = ''
    c:read_start(function(_, d)
      if not d then
        return
      end
      buf = buf .. d
      while true do
        local s, e, n = buf:find('Content%-Length: (%d+)\r\n\r\n')
        if not s or #buf < e + tonumber(n) then
          break
        end
        local m = vim.json.decode(buf:sub(e + 1, e + n))
        buf = buf:sub(e + n + 1)
        S.got[#S.got + 1] = m
        if on_request then
          on_request(S, m)
        end
      end
    end)
  end)
  S.path, S.pipe = path, p
  return S
end
local function send(S, parts, gap)
  assert(vim.wait(2000, function()
    return S.conn ~= nil
  end, 1))
  for _, x in ipairs(parts) do
    local done = false
    S.conn:write(x, function()
      done = true
    end)
    vim.wait(2000, function()
      return done
    end, 0)
    vim.wait(gap or 1)
  end
end
local function raw(over, name)
  local log = {}
  local d = vim.tbl_extend('force', {
    notification = function(m, p)
      log[#log + 1] = { 'note', m, vim.inspect(p):sub(1, 200), vim.in_fast_event() }
      put(name or '', unpack(log[#log]))
    end,
    server_request = function(m, p)
      put(name or '', 'request', m, vim.inspect(p):sub(1, 200), vim.in_fast_event())
      return { ok = true }
    end,
    on_error = function(c, e)
      put(
        name or '',
        'error',
        c,
        clean(type(e) == 'string' and e or vim.inspect(e)):sub(1, 300),
        vim.in_fast_event()
      )
    end,
    on_exit = function(c, s)
      put(name or '', 'exit', c, s, vim.in_fast_event())
    end,
  }, over or {})
  local S = serve()
  local c = vim.lsp.rpc.connect(S.path)(d)
  return S, c
end
local note = function(n, x)
  return { jsonrpc = '2.0', method = n, params = { x = x } }
end
function C.split_bytes()
  local S = raw()
  local all = frame(note('a', 1))
    .. frame(note('b', 'é'))
    .. 'some log line\n'
    .. frame({ jsonrpc = '2.0', id = 5, method = 'ask', params = {} })
  local parts = {}
  for i = 1, #all do
    parts[i] = all:sub(i, i)
  end
  send(S, parts, 0)
  vim.wait(30)
  put(#S.got, S.got)
end
function C.split_two()
  local all = frame(note('a', 1)) .. frame(note('b', 2))
  for i = 1, #all, 3 do
    local S = raw(nil, tostring(i))
    send(S, { all:sub(1, i), all:sub(i + 1) })
    vim.wait(5)
  end
end
function C.headers()
  local b = '{"jsonrpc":"2.0","method":"m","params":{"x":1}}' -- the encoder has no fixed order of the keys
  for i, h in ipairs({
    'content-length:%d\r\n\r\n',
    'CONTENT-LENGTH: \t%d\r\n\r\n',
    'Content-Type: x\r\nContent-Length: %d\r\n\r\n',
    'Content-Length: %d\r\nContent-Type: x\r\n\r\n',
    ' Content-Length: %d\r\n\r\n',
    'Content-Length : %d\r\n\r\n',
    'log\nlog: 4\nContent-Length: %d\r\n\r\n',
    'Content-Length: +%d\r\n\r\n',
    'Content-Length: %d.0\r\n\r\n',
    'Content-Length: 0x%d\r\n\r\n',
    'Content-Length: -%d\r\n\r\n',
    'Content-Length: %d \r\n\r\n',
    'Content-Length: 1 %d\r\n\r\n',
    'Content-Length: \r\n\r\n',
    'Content-Length: %d\n\n',
    'Content-Length: 0\r\n\r\nContent-Length: %d\r\n\r\n',
    'Content-Length: 5\r\nContent-Length: %d\r\n\r\n',
    '\r\n\r\n',
    'log Content-Length: %d\r\n\r\n',
    'Content-Length: 99999999999999999999\r\n\r\n%d',
  }) do
    local S, c = raw(nil, tostring(i))
    send(S, { h:format(#b) .. b, frame(note('after', 2)) })
    vim.wait(15)
    put(i, 'closing', c.is_closing())
  end
end
function C.bodies()
  for i, b in ipairs({
    '{',
    '',
    '{}',
    '[]',
    '1',
    'null',
    '"x"',
    'true',
    '{"id":1}',
    '{"id":1,"result":1}',
    '{"id":null,"result":1}',
    '{"id":null,"error":{"code":1,"message":"m"}}',
    '{"id":1,"result":1,"error":{"code":1}}',
    '{"id":1,"result":null,"error":null}',
    '{"method":1}',
    '{"method":"m","id":{}}',
    '{"method":"m","id":"s"}',
    '{"method":"m","id":1.5}',
    '{"method":"m","id":null,"params":null}',
    '{"method":"m","params":[1,null]}',
    '{"id":1.5,"result":1}',
    '{"id":"x","result":1}',
    '{"id":"1","result":1}',
    '{"id":1,"error":3}',
    '{"jsonrpc":"2.0","method":"\\u0000","params":"\\ud83d\\ude00\\ud800"}',
    '{"method":"m",}',
    '{"method":"m"} x',
    '\239\187\191{"method":"m"}',
    '{"method":"textDocument/publishDiagnostics"}',
    '{"method":"textDocument/publishDiagnostics","params":{"uri":"x","diagnostics":[]}}',
  }) do
    for _, pad in ipairs({ 0, BIG }) do
      local S, c = raw(nil, i .. '/' .. pad)
      c.request('ask', {}, function(e, r, id)
        put(i, 'reply', e, r, id, vim.in_fast_event())
      end, function(id)
        put(i, 'answered', id)
      end)
      send(
        S,
        {
          frame(b, #b > 1 and pad > 0 and pad or nil) .. frame(note('after', i)),
          frame(note('later', i)),
        }
      )
      vim.wait(15)
      put(i, 'closing', c.is_closing())
    end
  end
end
function C.ends()
  for i, parts in ipairs({
    {},
    { 'Content-Le' },
    { 'Content-Length: 50\r\n\r\n{"met' },
    { frame(note('a', 1)) },
    { frame(note('a', 1), BIG) },
    { frame(note('a', 1), BIG) .. frame(note('b', 1)) },
    { frame(note('a', 1), 300000) .. 'Content-Length: 3' },
  }) do
    for _, how in ipairs({ 'close', 'shutdown' }) do
      local S, c = raw(nil, i .. how)
      c.request('ask', {}, function(e, r)
        put(i, 'reply', e, r)
      end)
      send(S, parts, 0)
      S.conn[how](S.conn)
      vim.wait(40)
      put(i, 'closing', c.is_closing(), c.notify('x', {}), (c.request('y', {}, function() end)))
    end
  end
end
function C.inside()
  local S, c
  local log = {}
  S = serve(function(s, m)
    if m.method == 'one' then
      s.conn:write(
        frame({ jsonrpc = '2.0', id = m.id, result = { n = 1 } }, BIG) .. frame(note('between', 1))
      )
    elseif m.method == 'two' then
      s.conn:write(
        frame({ jsonrpc = '2.0', id = m.id, error = { code = -32800, message = 'cancelled' } })
          .. frame({ jsonrpc = '2.0', id = m.id, result = 1 })
      )
    elseif m.method == 'three' then
      s.conn:write(
        frame(note('before', 1), BIG) .. frame({ jsonrpc = '2.0', id = m.id, result = vim.NIL })
      )
    end
  end)
  c = vim.lsp.rpc.connect(S.path)({
    notification = function(m)
      put('note', m)
      if m == 'between' then
        put(
          'two',
          c.request('two', nil, function(...)
            put('two answered', ...)
          end)
        )
        local got
        put(
          'three',
          c.request('three', nil, function(e, r)
            got = true
            put('three answered', e, r)
          end)
        )
        put(
          'waited',
          vim.wait(500, function()
            return got
          end, 1)
        )
      end
    end,
    on_error = function(k, e)
      put('error', k, clean(vim.inspect(e)))
    end,
  })
  c.request('one', {}, function(e, r)
    put('one answered', e, r)
    error('in the callback')
  end)
  vim.wait(100)
  put(clean(vim.fn.execute('messages')):sub(1, 400))
end
-- Diagnostics of a server.
local file = vim.env.HOME .. '/diag.txt'
local uri = vim.uri_from_fname(file)
local function publish(n, over, u)
  local l = {}
  for i = 1, n do
    l[i] = vim.tbl_extend('force', {
      range = { start = { line = i % 3, character = 1 }, ['end'] = { line = i % 3, character = 3 } },
      message = 'm' .. i,
      severity = i % 4 + 1,
      source = 's',
      code = i,
    }, over or {})
  end
  return {
    jsonrpc = '2.0',
    method = 'textDocument/publishDiagnostics',
    params = { uri = u or uri, diagnostics = l },
  }
end
local function diags(b)
  local l = {}
  for i, d in ipairs(vim.diagnostic.get(b)) do
    if i < 4 then
      local x = vim.deepcopy(d)
      x.namespace = nil
      l[#l + 1] = vim.inspect(x):gsub('%s+', ' ')
    end
  end
  put('diagnostics', #vim.diagnostic.get(b), table.concat(l, ' ; '))
end
local function lsp(over, wrap)
  local S = serve(function(s, m)
    if m.method == 'initialize' then
      s.conn:write(frame({ jsonrpc = '2.0', id = m.id, result = { capabilities = {} } }))
    end
  end)
  local connect = vim.lsp.rpc.connect(S.path)
  local id = vim.lsp.start(vim.tbl_extend(
    'force',
    { name = 'x', cmd = wrap and function(d)
      return wrap(d, connect)
    end or connect },
    over or {}
  ))
  local c = vim.lsp.get_client_by_id(id)
  assert(vim.wait(3000, function()
    return c.initialized
  end, 1))
  return S, c
end
local function edit()
  vim.cmd('edit! ' .. file)
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'one', 'two', 'three' })
  return vim.api.nvim_get_current_buf()
end
local function ways(before, over, wrap, after)
  for _, pad in ipairs({ 0, BIG }) do
    local undo = before and before()
    local b = edit()
    local S, c = lsp(over, wrap)
    if after then
      after(c)
    end
    send(S, { frame(publish(5), pad > 0 and pad or nil) .. frame(note('window/x', 1)) })
    vim.wait(30)
    diags(b)
    c:stop(true)
    vim.diagnostic.reset()
    vim.wait(5)
    if undo then
      undo()
    end
  end
end
function C.publish()
  ways()
end
function C.w_dispatchers()
  ways(nil, nil, function(d, connect)
    local n = d.notification
    d.notification = function(m, p)
      put('seen', m, type(p))
      if p.diagnostics then
        table.remove(p.diagnostics, 1)
      end
      return n(m, p)
    end
    return connect(d)
  end)
end
function C.w_dispatchers_copy()
  ways(nil, nil, function(d, connect)
    local k = vim.tbl_keys(d)
    table.sort(k)
    put(k)
    local x = {}
    for a, f in pairs(d) do
      x[a] = function(...)
        put('seen', a)
        return f(...)
      end
    end
    return connect(x)
  end)
end
function C.w_client()
  ways(nil, nil, nil, function(c)
    c._notification = function(self, m, p)
      put('client', m, #(p.diagnostics or {}))
    end
  end)
end
function C.w_class()
  ways(function()
    local K = require('vim.lsp.client')
    local f = K._notification
    K._notification = function(s, m, p)
      put('class', m, #(p.diagnostics or {}))
      return f(s, m, p)
    end
    return function()
      K._notification = f
    end
  end)
end
function C.w_resolve()
  ways(nil, nil, nil, function(c)
    c._resolve_handler = function(_, m)
      put('resolve', m)
      return function(_, r)
        put('handler', #(r.diagnostics or {}))
      end
    end
  end)
end
function C.w_config()
  ways(nil, {
    handlers = {
      ['textDocument/publishDiagnostics'] = function(e, r, x)
        put('config', e, #r.diagnostics, x.method, x.client_id ~= nil)
      end,
    },
  })
end
function C.w_global()
  ways(function()
    local k = 'textDocument/publishDiagnostics'
    local f = vim.lsp.handlers[k]
    vim.lsp.handlers[k] = function(e, r, x)
      put('global', #r.diagnostics)
      r.diagnostics[1].message = 'changed'
      return f(e, r, x)
    end
    return function()
      vim.lsp.handlers[k] = f
    end
  end)
end
function C.w_on_publish()
  ways(function()
    local f = vim.lsp.diagnostic.on_publish_diagnostics
    vim.lsp.diagnostic.on_publish_diagnostics = function(e, r, x)
      put('on_publish', #r.diagnostics)
      return f(e, r, x)
    end
    return function()
      vim.lsp.diagnostic.on_publish_diagnostics = f
    end
  end)
end
function C.w_set()
  ways(function()
    local f = vim.diagnostic.set
    vim.diagnostic.set = function(n, b, d, o)
      put('set', #d)
      table.remove(d)
      return f(n, b, d, o)
    end
    return function()
      vim.diagnostic.set = f
    end
  end)
end
function C.w_decode()
  ways(function()
    local f = vim.json.decode
    vim.json.decode = function(s, o)
      put('decode', #s > 20000, o)
      return f(s, o)
    end
    return function()
      vim.json.decode = f
    end
  end)
end
function C.w_debug()
  vim.lsp.log.set_level('debug')
  ways()
  vim.lsp.log.set_level('warn')
  local t = table.concat(vim.fn.readfile(vim.lsp.log.get_filename()), '\n')
  local n = 0
  for _ in t:gmatch('rpc.receive[^\n]*publishDiagnostics') do
    n = n + 1
  end
  put('logged', n)
end
E.w_decode_early = function()
  local f = vim.json.decode
  vim.json.decode = function(s, o)
    put('decode', #s > 20000, o)
    return f(s, o)
  end
end
C.w_decode_early = C.publish
E.w_set_early = function()
  local f = vim.diagnostic.set
  vim.diagnostic.set = function(n, b, d, o)
    put('set', #d)
    table.remove(d)
    return f(n, b, d, o)
  end
end
C.w_set_early = C.publish
E.w_global_early = function()
  local k = 'textDocument/publishDiagnostics'
  local f = vim.lsp.handlers[k]
  vim.lsp.handlers[k] = function(e, r, x)
    put('global', #r.diagnostics)
    return f(e, r, x)
  end
end
C.w_global_early = C.publish
E.w_on_publish_early = function()
  local f = vim.lsp.diagnostic.on_publish_diagnostics
  vim.lsp.diagnostic.on_publish_diagnostics = function(e, r, x)
    put('on_publish', #r.diagnostics)
    return f(e, r, x)
  end
end
C.w_on_publish_early = C.publish
E.w_schedule_early = function()
  local f = vim.schedule
  N = 0
  vim.schedule = function(g)
    N = N + 1
    return f(g)
  end
end
function C.w_schedule_early()
  edit()
  local S = lsp()
  vim.wait(20)
  for _, p in ipairs({ false, BIG }) do
    N = 0
    send(S, { frame(publish(2), p or nil) })
    vim.wait(20)
    put(N)
  end
end
-- The messages without the calls that led there: ours are others for a large message.
local function said()
  return (
    clean(vim.fn.execute('messages'))
      :gsub('\n\t[^\n]*', '')
      :gsub('vim/diagnostic.lua:%d+', 'vim/diagnostic.lua')
  )
end
function C.odd()
  local b = edit()
  local S, c = lsp()
  local list = {
    publish(0),
    publish(2, nil, 'nothing'),
    publish(1, nil, 'file:///nowhere/x%20y'),
    publish(0, nil, 'file:///nowhere/z'),
    publish(1, nil, ''),
    publish(1, { severity = 9 }),
    publish(1, { severity = vim.NIL }),
    publish(1, { code = vim.NIL }),
    publish(1, { code = 1.5 }),
    publish(1, { code = 'é' }),
    publish(1, { message = '' }),
    publish(1, { message = 'a\nb\0c' }),
    publish(1, { message = { kind = 'markdown', value = 'x' } }),
    publish(1, { tags = { 1, 2, 1, 5 } }),
    publish(1, { tags = {} }),
    publish(1, { data = { 1 } }),
    publish(1, { relatedInformation = {} }),
    publish(
      1,
      { range = { start = { line = -1, character = 0 }, ['end'] = { line = 0, character = 1 } } }
    ),
    publish(
      1,
      { range = { start = { line = 0, character = 99 }, ['end'] = { line = 9, character = 1 } } }
    ),
    publish(
      1,
      { range = { start = { line = 0.5, character = 0 }, ['end'] = { line = 0, character = 1 } } }
    ),
    publish(1, { range = vim.NIL }),
    publish(1, { message = vim.NIL }),
  }
  local p = publish(1)
  p.params.version = 3
  list[#list + 1] = p
  p = publish(1)
  p.params.extra = 1
  list[#list + 1] = p
  p = publish(1)
  p.params.diagnostics = nil
  list[#list + 1] = p
  p = publish(1)
  p.params = nil
  list[#list + 1] = p
  p = publish(1)
  p.id = 4
  list[#list + 1] = p
  p = publish(1)
  p.jsonrpc = nil
  list[#list + 1] = p
  p = publish(1)
  p.jsonrpc = '1.0'
  list[#list + 1] = p
  for i, m in ipairs(list) do
    for _, pad in ipairs({ 0, BIG }) do
      vim.cmd('messages clear')
      local before = #vim.api.nvim_list_bufs()
      send(S, { frame(m, pad > 0 and pad or nil) .. frame(note('window/x', 1)) })
      vim.wait(20)
      put(i, pad)
      diags(nil)
      put(#vim.api.nvim_list_bufs() - before, said())
      vim.diagnostic.reset()
    end
  end
  put(vim.api.nvim_buf_get_name(b) == file, c:is_stopped())
end
function C.sync()
  -- What arrives while a synchronous request waits is handled in its order.
  local S = serve(function(s, m)
    if m.method == 'initialize' then
      s.conn:write(frame({ jsonrpc = '2.0', id = m.id, result = { capabilities = {} } }))
    elseif m.id then
      s.conn:write(
        frame(publish(3), BIG)
          .. frame(note('window/a', 1))
          .. frame({ jsonrpc = '2.0', id = m.id, result = { 1 } }, BIG)
          .. frame(note('window/b', 1))
      )
    end
  end)
  local b = edit()
  local id = vim.lsp.start({
    name = 'x',
    cmd = vim.lsp.rpc.connect(S.path),
    handlers = {
      ['window/a'] = function()
        put('a', #vim.diagnostic.get(b))
      end,
      ['window/b'] = function()
        put('b')
      end,
    },
  })
  local c = vim.lsp.get_client_by_id(id)
  vim.wait(3000, function()
    return c.initialized
  end, 1)
  vim.api.nvim_create_autocmd('DiagnosticChanged', {
    callback = function(a)
      put('changed', #a.data.diagnostics)
    end,
  })
  for _ = 1, 3 do
    put('sync', c:request_sync('test/ask', {}, 2000, b))
  end
  vim.wait(20)
end
