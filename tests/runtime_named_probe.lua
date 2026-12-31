local fn, api, rows = vim.fn, vim.api, {}
local root = fn.tempname()
local paths = { root .. '/a', root .. '/b', root .. '/c', root .. '/after' }
for i, path in ipairs(paths) do
  fn.mkdir(path .. '/plugin', 'p')
  fn.writefile({ 'let g:runtime_named_hits += ['..i..']' }, path .. '/plugin/test.vim')
  if i % 2 == 1 then
    fn.mkdir(path .. '/lua', 'p')
    fn.writefile({ 'return ' .. i }, path .. '/lua/testmodule.lua')
  end
end
local pack = root .. '/packages'
fn.mkdir(pack .. '/pack/examples/start/example/after', 'p')
vim.o.packpath = pack
vim.o.runtimepath = table.concat(paths, ',')
local function relative(text)
  return text:gsub(vim.pesc(root), '<tree>')
end
local function lookup(label, patterns, all, opts)
  local files = api.nvim__get_runtime(patterns, all, opts or {})
  local result = {}
  for _, path in ipairs(files) do result[#result + 1] = relative(path) end
  rows[#rows + 1] = { label, all, result }
  return result
end
local function inspect(label)
  local items = {}
  for _, item in ipairs(api.nvim__runtime_inspect()) do
    local path = relative(item.path)
    if path:find('<tree>', 1, true) then
      items[#items + 1] = { path, item.pos_in_rtp, item.after or false,
        item.pack_inserted or false, item.has_lua == nil and 'unknown' or item.has_lua }
    end
  end
  -- Option byte offsets include the length of the temporary directory.
  for _, item in ipairs(items) do
    local offset = item[2]
    item[2] = relative(vim.o.runtimepath:sub(1, offset))
  end
  rows[#rows + 1] = { label, items }
end
for _, all in ipairs({ false, true }) do
  for _, lua in ipairs({ false, true }) do
    local opts = { is_lua = lua }
    for i, patterns in ipairs({
      {}, { 3, false, {} }, { '' }, { 'plugin/test.vim' }, { 'lua/testmodule.lua' },
      { 'missing', 'lua/testmodule.lua', 'plugin/test.vim' },
      { 'plugin/test.vim', 'plugin/test.vim' }, { string.rep('x', 4500) },
    }) do
      lookup(('lookup %d %s'):format(i, lua), patterns, all, opts)
    end
    inspect('cache')
  end
end
vim.g.runtime_named_hits = {}
lookup('source', { 'plugin/test.vim' }, true, { do_source = true })
assert(vim.deep_equal(vim.g.runtime_named_hits, { 1, 2, 3, 4 }))
rows[#rows + 1] = { 'sourced', vim.g.runtime_named_hits }
fn.mkdir(paths[2] .. '/lua', 'p')
fn.writefile({ 'return true' }, paths[2] .. '/lua/testmodule.lua')
local cached = lookup('negative cached', { 'lua/testmodule.lua' }, true, { is_lua = true })
assert(#cached == 2)
vim.o.runtimepath = paths[2] .. ',' .. paths[1]
local updated = lookup('invalidated', { 'lua/testmodule.lua' }, true, { is_lua = true })
assert(#updated == 2 and updated[1] == '<tree>/b/lua/testmodule.lua')
inspect('reordered')
fn.delete(root, 'rf')
fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
