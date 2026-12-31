-- Code of the user in the middle of what vim.lsp does with completion items, tokens and diagnostics.
vim.o.swapfile = false
local function clean(e)
  return (tostring(e):gsub('0x%x+', '0x'):gsub('\n\t[^\n]*', ''))
end
local seed = 11
local function rnd(n)
  seed = (seed * 16807) % 2147483647
  return seed % n + 1
end
local function pick(t)
  return t[rnd(#t)]
end

local function items(result, prefix)
  local ok, found = pcall(vim.lsp.completion._lsp_to_complete_items, result, prefix, 1)
  if not ok then
    return put('ERROR', clean(found))
  end
  put(vim.tbl_map(function(i)
    return { i.word, i._fuzzy_score }
  end, found))
end
local plain = { { label = 'alpha' }, { label = 'beta' }, { label = 'Alp' }, { label = 'xalpy' } }
local calls = 0
local function wrap(place, name)
  local f = place[name]
  place[name] = function(...)
    calls = calls + 1
    return f(...)
  end
end
local function completion()
  for _, options in ipairs({ 'menu,fuzzy', 'menu', 'menu,fuzzy,nosort' }) do
    vim.o.completeopt = options
    calls = 0
    items(plain, 'alp')
    put(options, calls)
  end
end
function E.early_matchfuzzypos()
  wrap(vim.fn, 'matchfuzzypos')
end
C.early_matchfuzzypos = completion
function E.early_startswith()
  wrap(vim, 'startswith')
end
C.early_startswith = completion
function E.early_list_contains()
  wrap(vim, 'list_contains')
end
C.early_list_contains = completion
function C.late_wrappers()
  completion()
  for _, w in ipairs({
    { vim.fn, 'matchfuzzypos' },
    { vim, 'startswith' },
    { vim, 'list_contains' },
    { vim.api, 'nvim_get_option_value' },
    { vim, 'call' },
  }) do
    wrap(w[1], w[2])
    completion()
  end
  vim.fn.matchfuzzypos = function(list)
    return { list, { { 0 } }, { list[1] == 'beta' and 999 or 1 } }
  end
  completion()
end
function C.options_change()
  -- An item that sets an option when it is read.
  for _, option in ipairs({ 'ignorecase', 'smartcase', 'fuzzy' }) do
    for _, field in ipairs({ 'filterText', 'label', 'textEdit', 'sortText' }) do
      vim.o.ignorecase, vim.o.smartcase, vim.o.completeopt = false, option == 'smartcase', 'menu'
      vim.o.ignorecase = option == 'smartcase'
      local first = setmetatable({}, {
        __index = function(_, k)
          if k == field then
            if option == 'fuzzy' then
              vim.o.completeopt = 'menu,fuzzy'
            else
              vim.o[option] = not vim.o[option]
            end
          end
          return k == 'label' and 'Alpha' or nil
        end,
      })
      items({
        first,
        { label = 'alpine' },
        { label = 'ALPS' },
        { label = 'xAlp' },
        first,
        { label = 'alp' },
      }, 'Alp')
    end
  end
end

-- Semantic tokens.
local function tokens(data)
  local n = 0
  local id = vim.lsp.start({
    name = 'tokens',
    cmd = function()
      return {
        request = function(method, _, done)
          n = n + 1
          local me = n
          vim.schedule(function()
            done(nil, method == 'initialize' and {
              capabilities = {
                semanticTokensProvider = {
                  full = true,
                  legend = { tokenTypes = { 'a', 'b' }, tokenModifiers = { 'x' } },
                },
              },
            } or method == 'shutdown' and vim.NIL or { data = data }, me)
          end)
          return true, me
        end,
        notify = function()
          return true
        end,
        is_closing = function()
          return false
        end,
        terminate = function() end,
      }
    end,
  })
  local b = vim.api.nvim_get_current_buf()
  local state
  assert(vim.wait(5000, function()
    local h = vim.lsp.semantic_tokens.__STHighlighter.active[b]
    state = h and h.client_state[id]
    return state and state.current_result.tokens ~= nil
  end, 1))
  return state, b
end
local function marks(state, b)
  local shown = {}
  for _, m in ipairs(vim.api.nvim_buf_get_extmarks(b, state.namespace, 0, -1, { details = true })) do
    shown[#shown + 1] = ('%d:%d-%d %s'):format(m[2], m[3], m[4].end_col, m[4].hl_group)
  end
  table.sort(shown)
  put(#shown, table.concat(shown, ' '))
end
local data = { 0, 0, 5, 0, 1, 0, 6, 3, 1, 0, 1, 0, 5, 1, 1, 1, 2, 3, 0, 0 }
local function text()
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'local one', 'local two', 'three', 'four' })
  vim.bo.filetype = 'foo'
end
function C.token_fields()
  text()
  local state = tokens(data)
  local keys = vim.tbl_keys(state.current_result)
  table.sort(keys)
  put(keys, getmetatable(state.current_result), rawget(state.current_result, 'highlights') ~= nil)
end
function C.fold_reads_tokens()
  text()
  local state, b = tokens(data)
  vim.api.nvim_buf_clear_namespace(b, state.namespace, 0, -1)
  local seen = {}
  function _G.fold_of(line)
    seen[#seen + 1] = #(vim.lsp.semantic_tokens.get_at_pos(b, line - 1, 0) or {})
    return line == 2 and 1 or 0
  end
  vim.wo.foldmethod, vim.wo.foldexpr, vim.wo.foldlevel = 'expr', 'v:lua.fold_of(v:lnum)', 0
  for _ = 1, 3 do
    vim.cmd('redraw!')
    marks(state, b)
    put(seen, vim.tbl_map(vim.inspect, vim.lsp.semantic_tokens.get_at_pos(b, 0, 0) or {}))
    vim.cmd('normal! zx')
  end
end
-- The folds are made by a provider that draws before the one of the tokens: 'foldexpr' runs while
-- the tokens are marked.
local arm = false
function E.fold_while_marked()
  vim.api.nvim_set_decoration_provider(vim.api.nvim_create_namespace('early'), {
    on_win = function()
      if arm then
        arm = false
        vim.wo.foldmethod, vim.wo.foldexpr = 'expr', 'v:lua.fold_of(v:lnum)'
      end
    end,
  })
end
function C.fold_while_marked()
  text()
  local seen, b = {}, vim.api.nvim_get_current_buf()
  function _G.fold_of(line)
    seen[#seen + 1] = { line, #(vim.lsp.semantic_tokens.get_at_pos(b, 0, 0) or {}) }
    return 0
  end
  local state = tokens(data)
  arm = true
  vim.cmd('redraw!')
  put(seen)
  marks(state, b)
  put(#(vim.lsp.semantic_tokens.get_at_pos(b, 0, 0) or {}), #state.current_result.highlights)
end
function E.early_foldclosed()
  wrap(vim.fn, 'foldclosed')
end
function C.early_foldclosed()
  text()
  local state, b = tokens(data)
  calls = 0
  vim.cmd('2,3fold')
  vim.cmd('redraw!')
  marks(state, b)
  put(calls)
end

-- Diagnostics: JSON as text, through the client of a server.
local function publisher()
  local name = ('p%d.sock'):format(vim.uv.os_getpid())
  local pipe, server = assert(vim.uv.new_pipe(false)), nil
  assert(pipe:bind(name))
  local function send(body)
    server:write(('Content-Length: %d\r\n\r\n%s'):format(#body, body))
  end
  pipe:listen(1, function()
    server = assert(vim.uv.new_pipe(false))
    pipe:accept(server)
    server:read_start(function(_, chunk)
      if chunk and chunk:find('"initialize"', 1, true) then
        send('{"jsonrpc":"2.0","id":1,"result":{"capabilities":{}}}')
      end
    end)
  end)
  local arrived = 0
  local id = vim.lsp.start({
    name = 'p',
    cmd = vim.lsp.rpc.connect(name),
    handlers = {
      ['window/after'] = function()
        arrived = arrived + 1
      end,
    },
  })
  local client = assert(vim.lsp.get_client_by_id(id))
  assert(vim.wait(5000, function()
    return client.initialized
  end, 1))
  return function(body)
    local before = arrived
    send(body)
    send('{"jsonrpc":"2.0","method":"window/after","params":{}}')
    vim.wait(2000, function()
      return arrived > before
    end, 1)
  end
end
local file = vim.env.HOME .. '/d.txt'
local function shown()
  local list = vim.diagnostic.get(0)
  for _, d in ipairs(list) do
    d.namespace, d._extmark_id = nil, nil
  end
  put(list, clean(vim.fn.execute('messages')))
  vim.cmd('messages clear')
end
local small = {
  '0',
  '1',
  '2',
  '3',
  '-1',
  '-0',
  '01',
  '1.0',
  '1e0',
  '0.5',
  '1E1',
  '2147483648',
  '9007199254740993',
  '1e400',
  'null',
  'true',
  '"1"',
  '[]',
  '{}',
}
local strings = {
  '"m"',
  '""',
  '"\\n\\t\\"\\/\\\\"',
  '"\\u00e9\\ud83d\\ude00"',
  '"\\ud800"',
  '"\\udc00x"',
  '"\\u0000"',
  '"\255"',
  '"é"',
  'null',
  '3',
  '{"kind":"markdown","value":"v"}',
  '["a"]',
  '"\\x"',
  '"a\tb"',
}
local function number()
  return rnd(8) == 1 and pick(small) or tostring(rnd(3) - 1)
end
local function word()
  return rnd(7) == 1 and pick(strings) or '"w' .. rnd(4) .. '"'
end
local function object(fields)
  local parts = {}
  for _, f in ipairs(fields) do
    if rnd(25) ~= 1 then
      parts[#parts + 1] = ('"%s":%s'):format(f[1], f[2]())
    end
    if rnd(14) == 1 then
      parts[#parts + 1] = ('"%s":%s'):format(f[1], f[2]())
    end
  end
  for i = #parts, 2, -1 do
    local k = rnd(i)
    parts[i], parts[k] = parts[k], parts[i]
  end
  return '{' .. table.concat(parts, ',') .. '}'
end
local function list(count, make)
  local parts = {}
  for i = 1, rnd(count + 1) - 1 do
    parts[i] = make()
  end
  return '[' .. table.concat(parts, ',') .. ']'
end
local function position()
  return object({ { 'line', number }, { 'character', number } })
end
local function diagnostic()
  local fields = {
    {
      'range',
      function()
        return object({ { 'start', position }, { 'end', position } })
      end,
    },
    { 'message', word },
  }
  for _, f in ipairs({
    { 'severity', number },
    { 'source', word },
    { 'code', rnd(2) == 1 and number or word },
    {
      'tags',
      function()
        return list(3, number)
      end,
    },
  }) do
    if rnd(2) == 1 then
      fields[#fields + 1] = f
    end
  end
  return object(fields)
end
local function published(run)
  vim.cmd.edit(file)
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'one é', 'two', 'three' })
  local publish = publisher()
  local uri = '"' .. vim.uri_from_bufnr(0) .. '"'
  local function send(params, pad, tail)
    publish(
      '{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics",'
        .. (' '):rep(pad)
        .. params
        .. '}'
        .. (tail or '')
    )
    shown()
  end
  run(send, uri)
end
function C.published_json()
  published(function(send, uri)
    for i = 1, 500 do
      local params = object({
        {
          'uri',
          function()
            return uri
          end,
        },
        { 'version', number },
        {
          'diagnostics',
          function()
            return list(3, diagnostic)
          end,
        },
      })
      put(i, params:gsub('"file:[^"]*"', 'uri'))
      send('"params":' .. params, i % 4 == 0 and 0 or 33000)
    end
  end)
end
function C.published_twice()
  published(function(send, uri)
    local function one(line, more)
      return ('{"range":{"start":{"line":%d,"character":0},"end":{"line":%d,"character":1}},"message":"m%d"%s}'):format(
        line,
        line,
        line,
        more or ''
      )
    end
    for _, pad in ipairs({ 0, 33000 }) do
      send(
        ('"params":{"uri":%s,"diagnostics":[%s],"diagnostics":[%s]}'):format(uri, one(0), one(1)),
        pad
      )
      send(
        ('"params":{"uri":%s,"diagnostics":[%s]},"params":{"uri":%s,"diagnostics":[%s]}'):format(
          uri,
          one(0),
          uri,
          one(1)
        ),
        pad
      )
      send(
        ('"params":{"uri":%s,"diagnostics":[%s]}'):format(uri, one(2, ',"tags":[1],"tags":[2]')),
        pad
      )
      send(
        ('"params":{"uri":%s,"diagnostics":[%s]}'):format(
          uri,
          one(2, ',"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":2}}')
        ),
        pad
      )
    end
  end)
end
function E.early_str_byteindex()
  wrap(vim, 'str_byteindex')
end
function C.early_str_byteindex()
  published(function(send, uri)
    calls = 0
    send(
      ('"params":{"uri":%s,"diagnostics":[{"range":{"start":{"line":0,"character":1},"end":{"line":0,"character":2}},"message":"m"}]}'):format(
        uri
      ),
      0
    )
    put(calls)
  end)
end
function C.unknown_tag_in_log()
  vim.lsp.log.set_level('info')
  published(function(send, uri)
    send(
      ('"params":{"uri":%s,"diagnostics":[{"range":{"start":{"line":0,"character":1},"end":{"line":0,"character":2}},"message":"m","tags":[1,7]}]}'):format(
        uri
      ),
      0
    )
  end)
  local log = table.concat(vim.fn.readfile(vim.lsp.log.get_filename()), '\n')
  put(log:match('Unknown DiagnosticTag[^"\n]*'))
end
