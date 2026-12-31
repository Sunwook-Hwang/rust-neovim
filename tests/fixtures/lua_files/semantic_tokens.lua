-- Semantic tokens: the list of tokens as plugins see it, the marks, wrapped API functions and odd payloads.
-- cases: early_nvim_buf_set_extmark early_nvim_exec_autocmds early_nvim_buf_get_lines late_nvim_buf_set_extmark late_nvim_exec_autocmds late_nvim_buf_get_lines
vim.o.lines, vim.o.columns = 14, 60
vim.o.swapfile = false
local seed = 5
local function rnd(n)
  seed = (seed * 16807) % 2147483647
  return seed % n + 1
end
local function pick(t)
  return t[rnd(#t)]
end
local function clean(e)
  return (tostring(e):gsub('0x%x+', '0x'))
end
local function server(caps, answer)
  local S = { sent = {} }
  function S.cmd(d)
    S.dispatchers = d
    local id, closing = 0, false
    local function reply(cb, err, r)
      if S.sync then
        cb(err, r, id)
      else
        vim.schedule(function()
          cb(err, r, id)
        end)
      end
    end
    return {
      request = function(method, params, cb, nr)
        id = id + 1
        local me = id
        S.sent[#S.sent + 1] = method:match('[^/]+/?[^/]*$')
        local function done(err, r)
          if nr then
            nr(me)
          end
          cb(err, r, me)
        end
        if method == 'initialize' then
          vim.schedule(function()
            done(nil, { capabilities = caps })
          end)
        elseif method == 'shutdown' then
          vim.schedule(function()
            done(nil, nil)
          end)
        else
          vim.schedule(function()
            done(answer(method, params, S))
          end)
        end
        return true, me
      end,
      notify = function(method)
        if method == 'exit' then
          closing = true
          d.on_exit(0, 0)
        end
        return true
      end,
      is_closing = function()
        return closing
      end,
      terminate = function()
        closing = true
      end,
    }
  end
  return S
end
local function names(p, n)
  local t = {}
  for i = 1, n do
    t[i] = p .. i
  end
  return t
end
local function start(S, name)
  local id = vim.lsp.start({ name = name or 's', cmd = S.cmd })
  local c = vim.lsp.get_client_by_id(id)
  assert(vim.wait(5000, function()
    return c.initialized
  end, 2))
  return c
end
local function cur(c, buf)
  local h = vim.lsp.semantic_tokens.__STHighlighter.active[buf or 0]
  return h and h.client_state[c.id] and h.client_state[c.id].current_result or {}
end
local function marks(c, buf, what)
  local ok, e = pcall(vim.cmd, 'redraw!')
  if not ok then
    put(what, 'redraw', clean(e))
  end
  vim.wait(10)
  local ns = vim.api.nvim_get_namespaces()['nvim.lsp.semantic_tokens:' .. c.id]
  local l = {}
  for _, m in ipairs(vim.api.nvim_buf_get_extmarks(buf, ns, 0, -1, { details = true })) do
    l[#l + 1] = ('%d:%d-%d:%d %s %s'):format(
      m[2],
      m[3],
      m[4].end_row,
      m[4].end_col,
      tostring(m[4].hl_group),
      tostring(m[4].priority)
    )
  end
  table.sort(l)
  put(what, #l, table.concat(l, ', '))
end
local function hl(c, buf, what)
  local r = cur(c, buf)
  local h = r.highlights
  local l = {}
  for _, t in ipairs(h or {}) do
    local m = vim.tbl_map(tostring, vim.tbl_keys(t.modifiers))
    table.sort(m)
    l[#l + 1] = ('%s:%s-%s:%s %s [%s] %s'):format(
      t.line,
      t.start_col,
      t.end_line,
      t.end_col,
      tostring(t.type),
      table.concat(m, '+'),
      tostring(t.marked)
    )
  end
  local k = {}
  for x in pairs(r) do
    k[#k + 1] = x
  end
  table.sort(k)
  put(
    what,
    type(h),
    table.concat(l, ', '),
    'fields',
    what:find('fields') and table.concat(k, ',') or ''
  )
end
local function wait(c, buf, v)
  return vim.wait(3000, function()
    return cur(c, buf).tokens and cur(c, buf).version == vim.lsp.util.buf_versions[buf]
  end, 2)
end
local text = {
  'one two three',
  'héé 😀x 가나',
  '',
  'four',
  'five six seven',
  'eight',
  'nine',
  'ten',
  'eleven',
  'twelve',
  'a b c d',
  'x',
}
local function buffer(ft)
  vim.cmd('enew!')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, text)
  vim.bo.filetype = ft == nil and 'foo' or ft
  return vim.api.nvim_get_current_buf()
end
local data = { 0, 0, 3, 0, 1, 0, 4, 3, 1, 3, 1, 0, 3, 0, 0, 0, 4, 30, 1, 2, 2, 0, 4, 1, 1 }
local function caps(over)
  return {
    semanticTokensProvider = vim.tbl_extend(
      'force',
      { full = true, legend = { tokenTypes = names('t', 3), tokenModifiers = names('m', 4) } },
      over or {}
    ),
  }
end
local function simple(d, over, ft)
  local buf = buffer(ft)
  local S = server(caps(over), function()
    return nil, { data = vim.deepcopy(d), resultId = 'r' }
  end)
  local c = start(S)
  return c, buf, S
end
function C.plain()
  local c, b = simple(data)
  wait(c, b)
  hl(c, b, 'fields before')
  marks(c, b, 'marks')
  hl(c, b, 'after')
  put(vim.lsp.semantic_tokens.get_at_pos(b, 0, 1))
end
function C.fields_later()
  local c, b = simple(data)
  wait(c, b)
  marks(c, b, 'marks')
  hl(c, b, 'fields after')
  marks(c, b, 'again')
end
function C.identity()
  local c, b = simple(data)
  wait(c, b)
  local r = cur(c, b)
  put(
    r.highlights == r.highlights,
    rawequal(r.highlights[1], vim.lsp.semantic_tokens.get_at_pos(b, 0, 0)),
    r.highlights[1].line
  )
  r.highlights[1].type = 'mine'
  marks(c, b, 'changed by the user')
end
local function wrap(name, note)
  local f = vim.api[name]
  local n = 0
  vim.api[name] = function(...)
    local x = note(...)
    if x then
      n = n + 1
    end
    return f(...)
  end
  return function()
    return n
  end
end
local count
for name, note in pairs({
  nvim_buf_set_extmark = function(_, _, _, _, o)
    return (o.hl_group or ''):find('^@lsp')
  end,
  nvim_exec_autocmds = function(e)
    return e == 'LspTokenUpdate'
  end,
  nvim_buf_get_lines = function()
    return true
  end,
}) do
  E['early_' .. name] = function()
    count = wrap(name, note)
  end
  C['early_' .. name] = function()
    local c, b = simple(data)
    wait(c, b)
    marks(c, b, 'marks')
    put(name == 'nvim_buf_get_lines' and count() > 0 or count())
  end
  C['late_' .. name] = function()
    local c, b = simple(data)
    wait(c, b)
    count = wrap(name, note)
    marks(c, b, 'marks')
    put(name == 'nvim_buf_get_lines' or count())
  end
end
function C.autocmds()
  local c, b = simple(data)
  local log = {}
  vim.api.nvim_create_autocmd('LspTokenUpdate', {
    buffer = b,
    callback = function(a)
      log[#log + 1] = a.data.token.type .. a.data.token.line .. tostring(a.data.token.marked)
    end,
  })
  wait(c, b)
  marks(c, b, 'marks')
  put(log)
  vim.api.nvim_create_autocmd('LspTokenUpdate', {
    pattern = '*',
    callback = function(a)
      log[#log + 1] = 'p' .. a.data.token.type
    end,
  })
  log = {}
  vim.lsp.semantic_tokens.force_refresh(b)
  vim.wait(200, function()
    return cur(c, b).version ~= nil
  end)
  marks(c, b, 'marks')
  put(log)
end
function C.priorities(list)
  for i, p in
    ipairs(list or { 95, 0, 65535, 65534, 65533, 65532, 70000, -1, 1.5, '95', 'x', false })
  do
    vim.hl.priorities.semantic_tokens = p
    vim.cmd('messages clear')
    local c, b = simple(data)
    wait(c, b)
    marks(c, b, 'priority ' .. i)
    put(clean(vim.fn.execute('messages')))
    c:stop(true)
  end
end
function C.legends()
  for i, l in ipairs({
    { tokenTypes = { 'a', 2, 'c' }, tokenModifiers = { 'x', 'y', 'z', 'w' } },
    { tokenTypes = { 'a', vim.NIL, 'c' }, tokenModifiers = { 'x', 5, 'z', 'w' } },
    { tokenTypes = {}, tokenModifiers = {} },
    { tokenTypes = { 'a' } },
    { tokenModifiers = { 'a' } },
    {
      tokenTypes = { ('n'):rep(100), ('k'):rep(190) },
      tokenModifiers = { ('m'):rep(80), 'x', 'y', 'z' },
    },
    { tokenTypes = { 'a\0b', '\255' }, tokenModifiers = { '', 'é', 'z', 'w' } },
    vim.NIL,
  }) do
    vim.cmd('messages clear')
    local c, b = simple(data, { legend = l })
    wait(c, b)
    hl(c, b, 'legend ' .. i)
    marks(c, b, 'marks')
    put(clean(vim.fn.execute('messages')))
    c:stop(true)
  end
end
function C.filetypes()
  for _, ft in ipairs({ '', 'a.b', 'a-b_c', ('x'):rep(70), ('x'):rep(180) }) do
    local c, b = simple(data, nil, ft)
    wait(c, b)
    marks(c, b, ft)
    c:stop(true)
  end
end
function C.payloads()
  local list = {
    {},
    { 0 },
    { 0, 0, 3, 0 },
    { 0, 0, 3, 0, 1, 0 },
    { 0, 0, 3, 0, 16 },
    { 0, 0, 3, 0, 255 },
    { 0, 0, 3, 9, 1 },
    { 0, 0, 3, -1, 1 },
    { 0, 0, 3, 0.5, 1 },
    { 0.5, 0, 3, 0, 1 },
    { 0, 0.5, 3, 0, 1 },
    { 0, 0, 2.5, 0, 1 },
    { 0, 0, 3, 0, 1.5 },
    { -1, 0, 3, 0, 1 },
    { 0, -1, 3, 0, 1 },
    { 0, 0, -3, 0, 1 },
    { 3, 0, 3, 0, 1, -2, 0, 3, 1, 0 },
    { '0', 0, 3, 0, 1 },
    { 0, 0, '3', 0, 1 },
    { 0, 0, 3, '0', '1' },
    { vim.NIL, 0, 3, 0, 1 },
    { 0, 0, vim.NIL, 0, 1 },
    { 0, 0, 3, 0, vim.NIL },
    { 0, 0, 3, vim.NIL, 0 },
    { 40, 0, 3, 0, 1 },
    { 2 ^ 31, 0, 3, 0, 1 },
    { 0, 2 ^ 31, 3, 0, 1 },
    { 0, 0, 2 ^ 31 - 1, 0, 1 },
    { 2 ^ 53, 0, 3, 0, 1 },
    { 0, 0, 3, 0, -1 },
    { 0, 0, 3, 0, 2 ^ 32 },
    { 0, 0, 0, 0, 1 },
    { 0, 3, 200, 1, 0 },
    { 0 / 0, 0, 3, 0, 1 },
    { 0, 0, 1 / 0, 0, 1 },
    { 1, 1, 2, 0, 0, 0, 1, 2, 1, 1, 0, 2, 1, 0, 0 },
    5,
    'x',
    vim.NIL,
    false,
  }
  for i, d in ipairs(list) do
    vim.cmd('messages clear')
    local c, b = simple(d)
    vim.wait(60, function()
      return cur(c, b).tokens
    end, 2)
    hl(c, b, 'payload ' .. i)
    marks(c, b, 'marks')
    put(clean(vim.fn.execute('messages')))
    put(
      cur(c, b).tokens,
      cur(c, b).version,
      c.name,
      vim.lsp.semantic_tokens.__STHighlighter.active[b].client_state[c.id].active_request
    )
    c:stop(true)
  end
end
function C.flow()
  -- Random deltas, ranges, refreshes, edits, folds and drawings.
  local old
  for round = 1, 12 do
    local buf = buffer()
    local kind = pick({
      { full = { delta = true } },
      { full = true, range = true },
      { full = { delta = true }, range = true },
      { range = true },
    })
    local id = 0
    local function fresh(n)
      local d = {}
      for _ = 1, n do
        vim.list_extend(d, { rnd(3) - 1, rnd(5) - 1, rnd(6), rnd(4) - 1, rnd(16) - 1 })
      end
      return d
    end
    local S = server(caps(kind), function(method)
      id = id + 1
      if rnd(12) == 1 then
        return nil, nil
      end
      if rnd(15) == 1 then
        return { code = -32801, message = 'modified' }
      end
      if method:find('delta') then
        local e = {}
        for k = 1, rnd(3) - 1 do
          e[k] = {
            start = (4 - k) * 5,
            deleteCount = pick({ 0, 5, 10 }),
            data = rnd(2) == 1 and fresh(rnd(2)) or nil,
          }
        end
        return nil, { edits = e, resultId = id }
      end
      return nil, { data = fresh(rnd(7)), resultId = rnd(6) > 1 and id or nil }
    end)
    local c = start(S, 'flow' .. round)
    vim.wait(2000, function()
      return cur(c, buf).tokens
    end, 2)
    for step = 1, 12 do
      local what = rnd(8)
      if what == 1 then
        vim.api.nvim_buf_set_lines(buf, rnd(5), rnd(5) + 5, false, { 'new', 'lines' })
      elseif what == 2 then
        vim.lsp.semantic_tokens.force_refresh(buf)
      elseif what == 3 then
        hl(c, buf, 'fields')
      elseif what == 4 then
        put(#(vim.lsp.semantic_tokens.get_at_pos(buf, rnd(6) - 1, rnd(4)) or {}))
      elseif what == 5 then
        pcall(vim.cmd, '2,4fold')
      elseif what == 6 then
        S.dispatchers.server_request('workspace/semanticTokens/refresh', {})
        vim.wait(250)
      elseif what == 7 then
        vim.cmd('normal! zR')
      else
        vim.lsp.semantic_tokens.enable(false, { bufnr = buf })
        vim.lsp.semantic_tokens.enable(true, { bufnr = buf })
      end
      vim.wait(15)
      marks(c, buf, round .. ' ' .. step .. ' did ' .. what)
    end
    put(cur(c, buf).result_id, cur(c, buf).tokens, #S.sent)
    if round % 3 == 0 then
      vim.cmd('bwipe!')
    elseif round % 3 == 1 then
      vim.lsp.buf_detach_client(buf, c.id)
      marks(c, buf, 'detached')
    else
      vim.cmd('silent! edit!')
      marks(c, buf, 'edit')
    end
    c:stop(true)
  end
end
