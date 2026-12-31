local re = vim.re
local glob = vim.glob
local watchfiles = require('vim.lsp._watchfiles')
local watch = vim._watch
local lpeg = require('lpeg')
assert(vim.lpeg == lpeg)

local function pack(...)
  local result = { n = select('#', ...), ... }
  local values = {}
  for i = 1, result.n do
    values[i] = result[i] == nil and vim.NIL or result[i]
  end
  return values
end

local result = {
  pack(re.match('name=한글42', [[ {%a+} '=' {.+} ]])),
  pack(re.find('*** item-012 ***', [[ 'item-' %d+ ]])),
  pack(re.find('x', [[ 'missing' ]])),
  pack(re.gsub('한12글00', [[ {%d+} ]], '[%1]')),
  pack(re.compile([[ S <- '(' (S / [abc])* ')' !. ]]):match('(a(b)c)')),
  pack(re.match('x\0y', [[ { . . . } ]])),
}

local glob_cases = {
  { '', '' }, { '', 'anything' }, { '**/*.lua', 'root/file.lua' },
  { '**/*.lua', 'file.lua' }, { '*.lua', 'root/file.lua' },
  { '**/{src,test}/**/*.[ch]', '/root/src/deep/a.c' },
  { '**/{src,test}/**/*.[ch]', '/root/other/deep/a.c' },
  { 'file[!0-9].txt', 'file9.txt' }, { 'file[!0-9].txt', 'filex.txt' },
  { '**/한글?.txt', 'dir/한글1.txt' }, { '?', '🤠' },
  { 'dir/*/file.txt', 'dir/path/deep/file.txt' },
}
for _, case in ipairs(glob_cases) do
  result[#result + 1] = pack(glob.to_lpeg(case[1]):match(case[2]))
end

local watches, timers, changes = {}, {}, {}
local cancelled = 0
vim.defer_fn = function(callback)
  timers[#timers + 1] = callback
  return {}
end
vim.lsp.get_client_by_id = function(id)
  assert(id == 42)
  return {
    id = id,
    name = 'lpeg-golden',
    workspace_folders = { { uri = 'file:///lpeg-root' } },
    capabilities = { workspace = { didChangeWatchedFiles = { dynamicRegistration = true } } },
    notify = function(_, method, params)
      assert(method == 'workspace/didChangeWatchedFiles')
      for _, item in ipairs(params.changes) do
        changes[#changes + 1] = { item.uri, item.type }
      end
    end,
  }
end
watchfiles._watchfunc = function(root, options, callback)
  watches[root] = { options = options, callback = callback }
  return function()
    cancelled = cancelled + 1
  end
end
watchfiles.register({
  id = 'lpeg-golden',
  registerOptions = {
    watchers = {
      { globPattern = '**/*.{lua,scm}' },
      { globPattern = { baseUri = 'file:///lpeg-root', pattern = 'src/**/*.rs' }, kind = 1 },
    },
  },
}, 42)

local root = assert(watches['/lpeg-root'])
local events = {
  { '/lpeg-root/src/a.lua', 'Created' }, { '/lpeg-root/src/a.lua', 'Created' },
  { '/lpeg-root/src/a.lua', 'Changed' }, { '/lpeg-root/src/a.rs', 'Changed' },
  { '/lpeg-root/src/a.rs', 'Created' }, { '/lpeg-root/src/a.txt', 'Deleted' },
  { '/lpeg-root/.git/objects/a.lua', 'Created' },
  { '/lpeg-root/node_modules/module/src/a.scm', 'Created' },
}
for _, event in ipairs(events) do
  local path, kind = unpack(event)
  local included = root.options.include_pattern:match(path) ~= nil
  local excluded = root.options.exclude_pattern:match(path) ~= nil
  result[#result + 1] = { path, included, excluded }
  if included and not excluded then
    root.callback(path, watch.FileChangeType[kind])
  end
end
for _, timer in ipairs(timers) do
  timer()
end
watchfiles.unregister({ id = 'lpeg-golden' }, 42)
result[#result + 1] = changes
result[#result + 1] = cancelled

-- LuaJIT-specific argument conversion, error strings and capture lifetimes.
local function api_errors()
  result[#result + 1] = pack(pcall(lpeg.P, nil))
  result[#result + 1] = pack(pcall(lpeg.R, 'a'))
  result[#result + 1] = pack(pcall(lpeg.match, '', {}))
  result[#result + 1] = pack(pcall(lpeg.pcode, false))
  result[#result + 1] = pack(pcall(lpeg.ptree, 'abc'))
  result[#result + 1] = pack(lpeg.type(lpeg.V()), lpeg.P(1.5):match('ab'))
  result[#result + 1] = pack(lpeg.Carg(1.5):match('', 1.5, 'arg'))
  result[#result + 1] = pack(lpeg.Cmt('', function() return 1.5, 'capture' end):match('ab'))
  local accumulator = lpeg.P('y') % function(previous, next)
    return previous .. next
  end
  local substitution = lpeg.Cs(lpeg.Cc('x') * accumulator)
  result[#result + 1] = pack(pcall(lpeg.match, substitution, 'y'))
  result[#result + 1] = pack(pcall(lpeg.match, lpeg.C(accumulator), 'y'))
  local function accumulate(table, value)
    table[#table + 1] = value
    return table
  end
  local table_capture = lpeg.Ct(lpeg.Cc('x') * (lpeg.P('y') % accumulate))
  result[#result + 1] = pack(table_capture:match('y'))
  local object = {}
  local failed = lpeg.P('x') / function() error(object) end
  local ok, caller_error = pcall(lpeg.match, failed, 'x')
  result[#result + 1] = { ok, caller_error == object }
end

local function callback_order()
  local trace = {}
  local meta = {
    __eq = function()
      trace[#trace + 1] = 'equal'
      return true
    end,
  }
  local group = setmetatable({}, meta)
  local key = setmetatable({}, meta)
  local pattern = lpeg.Cg(lpeg.C('x'), group) * lpeg.Cb(key)
  result[#result + 1] = pack(pattern:match('x'))
  result[#result + 1] = pack((lpeg.Cg(lpeg.C('x')) * lpeg.Cb(nil)):match('x'))
  local grammar = setmetatable({ 'initial', ['01'] = false }, {
    __index = function(_, name)
      trace[#trace + 1] = name
      return lpeg.P('x')
    end,
  })
  result[#result + 1] = pack(lpeg.P(grammar):match('x'))
  result[#result + 1] = trace
  local ffi = require('ffi')
  result[#result + 1] = pack(pcall(lpeg.S, ffi.new('int', 1)))
end

local function capture_lifetimes()
  local weak = setmetatable({}, { __mode = 'v' })
  do
    local recursive
    recursive = lpeg.P('x') / function() return recursive end
    recursive:match('x')
    weak[1] = recursive
  end
  local function make_pattern()
    local key = {}
    return lpeg.Cg(lpeg.Cc(function() return 'retained' end), key) * lpeg.Cb(key)
  end
  local pattern = make_pattern()
  collectgarbage()
  collectgarbage()
  result[#result + 1] = { weak[1] == nil, pattern:match('')() }

  local meta = getmetatable(pattern)
  meta.__gc(pattern)
  local keys = vim.tbl_keys(meta)
  table.sort(keys)
  result[#result + 1] = { keys, meta.__index == lpeg, debug.getinfo(lpeg.P).what }
end

api_errors()
callback_order()
capture_lifetimes()

io.write(vim.json.encode(result), '\n')
