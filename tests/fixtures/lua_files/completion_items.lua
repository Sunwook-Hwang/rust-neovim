-- Random completion results, with values that no server should send, become the items of the menu.
local seed = 7
local function rnd(n)
  seed = (seed * 16807) % 2147483647
  return seed % n + 1
end
local function pick(t)
  return t[rnd(#t)]
end
local NONE = {}
local texts = {
  'alpha',
  'Alpha',
  'alphabet',
  'beta_alpha',
  'ALPHA',
  'al pha',
  '',
  'é_alpha',
  '한글alpha',
  'a\0lpha',
  '\255alpha',
  ('x'):rep(300) .. 'alpha',
  'alp()',
  '.alpha',
  'l',
  'İalpha',
  'ﬀalpha',
}
local odd = { vim.NIL, false, true, 3, 1.5, {}, { 1 }, 0 / 0, '', NONE }
local function text()
  if rnd(14) == 1 then
    return pick(odd)
  end
  return pick(texts)
end
local function maybe(f)
  if rnd(3) == 1 then
    return f()
  end
  return NONE
end
local function set(t, k, v)
  if v ~= NONE then
    t[k] = v
  end
end
local function item()
  if rnd(150) == 1 then
    return pick({ vim.NIL, 'text', 4, false })
  end
  local t = {}
  set(t, 'label', text())
  set(t, 'filterText', maybe(text))
  set(t, 'sortText', maybe(text))
  set(t, 'insertText', maybe(text))
  set(
    t,
    'insertTextFormat',
    maybe(function()
      return pick({ 1, 2, 2, vim.NIL, 3 })
    end)
  )
  set(
    t,
    'kind',
    maybe(function()
      return pick({ 1, 2, 16, 16, 25, 26, 0, -1, 1.5, 'Text', '3', 0 / 0, vim.NIL, false, 'Color' })
    end)
  )
  set(
    t,
    'documentation',
    maybe(function()
      return pick({
        'doc',
        '',
        '#ff0000',
        'rgb(1, 2, 3)',
        '#abc',
        { kind = 'markdown', value = 'md' },
        { value = 3 },
        {},
        5,
        vim.NIL,
        false,
        { value = '#00ff00' },
      })
    end)
  )
  set(t, 'detail', maybe(text))
  set(
    t,
    'labelDetails',
    maybe(function()
      local d = {}
      set(d, 'detail', maybe(text))
      set(d, 'description', maybe(text))
      return pick({ d, d, d, vim.NIL, 'x', false })
    end)
  )
  set(
    t,
    'deprecated',
    maybe(function()
      return pick({ true, false, vim.NIL, 0 })
    end)
  )
  set(
    t,
    'tags',
    maybe(function()
      return pick({ { 1 }, {}, { 2 }, { vim.NIL, 1 }, { '1' }, { 1.0 }, vim.NIL, false, 1 })
    end)
  )
  set(
    t,
    'textEdit',
    maybe(function()
      local e = {}
      set(e, 'newText', maybe(text))
      local r = {
        start = { line = pick({ 0, 0, 0, 1 }), character = pick({ 0, 1, 2, 3, 5, 50, -1 }) },
        ['end'] = { line = 0, character = 4 },
      }
      if rnd(2) == 1 then
        e.range = r
      else
        e.insert = r
        e.replace = r
      end
      return pick({ e, e, e, e, vim.NIL, false, 'x' })
    end)
  )
  if rnd(40) == 1 then
    return setmetatable({}, { __index = t })
  end
  return t
end
local function clean(e)
  return (tostring(e):gsub('^%S*/', ''):gsub('0x%x+', '0x'))
end
local function show(c, items)
  local n = c.user_data
  local which = '?'
  if type(n) == 'table' and n.nvim then
    for i, x in pairs(items) do
      if x == n.nvim.lsp.completion_item then
        which = i
      end
    end
  end
  local keys = vim.tbl_keys(c)
  table.sort(keys)
  local o = { which }
  for _, k in ipairs(keys) do
    o[#o + 1] = k
      .. '='
      .. (k == 'user_data' and '' or type(c[k]) == 'table' and '{}' or clean(vim.inspect(c[k])))
  end
  return table.concat(o, ',')
end
local converts = {
  function(i)
    return { abbr = 'c' .. tostring(i.label) }
  end,
  function()
    return { user_data = 'mine' }
  end,
  function(i)
    vim.o.completeopt = i.kind and 'menu' or 'menu,fuzzy'
    return {}
  end,
  function(i)
    vim.o.ignorecase = not vim.o.ignorecase
    return { word = 'w' }
  end,
  function()
    return 5
  end,
  function(i)
    return { _fuzzy_score = i.kind }
  end,
}
local function run(seed0, count, rounds)
  local handles
  for i = 1, 60 do
    local n, v = debug.getupvalue(vim.lsp.completion._lsp_to_complete_items, i)
    if n == 'buf_handles' then
      handles = v
    end
  end
  assert(handles)
  local notes = 0
  vim.notify = function(m)
    notes = notes + 1
  end
  for r = 1, rounds do
    seed = seed0 * 1000 + r
    vim.o.completeopt =
      pick({ 'menu', 'menu,fuzzy', 'menu,fuzzy', 'menu,fuzzy,nosort', 'menuone,nosort' })
    vim.o.ignorecase = rnd(2) == 1
    vim.o.smartcase = rnd(2) == 1
    local items = {}
    for i = 1, rnd(count) do
      items[i] = item()
    end
    if rnd(12) == 1 then
      items[rnd(#items)] = nil
    end
    if rnd(12) == 1 then
      items = setmetatable({}, { __index = items })
    end
    local result = rnd(3) == 1 and items
      or {
        items = items,
        isIncomplete = pick({ true, false, false, vim.NIL }),
        itemDefaults = rnd(4) == 1
            and {
              insertTextFormat = 2,
              data = 1,
              editRange = {
                start = { line = 0, character = 1 },
                ['end'] = { line = 0, character = 2 },
              },
            }
          or nil,
      }
    local prefix = pick({
      '',
      'a',
      'al',
      'alp',
      'Al',
      'AL',
      '.',
      'l a',
      'é',
      'zz',
      'h',
      '\255',
      'a\0',
      'i',
      '한',
      'pha',
    })
    local cv = rnd(4) == 1 and rnd(#converts) or 0
    handles[vim.api.nvim_get_current_buf()] = cv > 0
        and {
          convert = converts[cv],
          cmp = rnd(5) == 1 and function()
            return false
          end or nil,
        }
      or nil
    local opt = vim.o.completeopt
      .. (vim.o.ignorecase and ' ic' or '')
      .. (vim.o.smartcase and ' scs' or '')
    notes = 0
    local args = pick({ {}, {}, { 1, 'xx alpha', 0, 'utf-16' }, { 0, 'é alpha', 0, 'utf-8' } })
    local ok, res =
      pcall(vim.lsp.completion._lsp_to_complete_items, result, prefix, 7, unpack(args, 1, 4))
    local line = ('%d [%s] %q cv%d n%d '):format(r, opt, prefix, cv, notes)
    if not ok then
      put(line .. 'ERROR ' .. clean(res))
    else
      local o = {}
      for i, c in ipairs(res) do
        o[i] = show(c, items)
      end
      put(line .. #res .. ' ' .. table.concat(o, ' ; '))
    end
  end
  local g = vim.fn.getcompletion('@lsp.color', 'highlight')
  put(table.concat(g, ' '))
end
function C.one()
  run(1, 4, 3000)
end
function C.two()
  run(2, 2, 3000)
end
function C.many()
  run(3, 40, 400)
end
