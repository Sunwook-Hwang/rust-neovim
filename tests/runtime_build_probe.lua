local fn, api, root, rows = vim.fn, vim.api, vim.fn.tempname(), {}
local function mkdir(dir)
  local full = root .. '/' .. dir
  fn.mkdir(full, 'p')
  fn.writefile({'fixture'}, full .. '/runtime-build-file')
  return full
end
local ordinary = mkdir('ordinary')
local after = mkdir('after')
local notafter = mkdir('notafter')
local comma = mkdir('comma,name')
local wild = mkdir('wild-a')
mkdir('wild-b')
local package = mkdir('packages')
local compact = mkdir('compact')
mkdir('packages/pack/group/start/foo')
mkdir('packages/pack/group/start/foo/after')
mkdir('packages/pack/group/start/bar')
mkdir('packages/start/short')
mkdir('packages/start/short/after')
mkdir('compact/start/one')
mkdir('compact/start/one/after')
local function option(entries)
  local escaped = {}
  for i, entry in ipairs(entries) do escaped[i] = fn.escape(entry, ',') end
  return table.concat(escaped, ',')
end
local function normalized(path)
  return (path:gsub(vim.pesc(root), '<tree>'))
end
local function capture(label, rtp, pp)
  vim.o.packpath, vim.o.runtimepath = option(pp), option(rtp)
  local files = api.nvim_get_runtime_file('runtime-build-file', true)
  local result, seen = {}, {}
  for _, item in ipairs(api.nvim__runtime_inspect()) do
    local name = normalized(item.path)
    assert(not seen[name], name)
    seen[name] = true
    result[#result+1] = { name, item.after or false, item.pack_inserted or false,
                         normalized(vim.o.runtimepath:sub(1, item.pos_in_rtp)) }
  end
  for i, value in ipairs(files) do files[i] = normalized(value) end
  rows[#rows+1] = { label, result, files }
  return result, files
end
local _, order = capture('insert before after', {ordinary, package, after}, {package})
assert(order[1] == '<tree>/ordinary/runtime-build-file')
assert(order[#order] == '<tree>/after/runtime-build-file')
capture('absent from rtp', {ordinary, after}, {package,compact})
capture('pack duplicates', {package, package, after}, {package,package,compact,compact})
capture('after from beginning', {after, ordinary, after}, {package})
capture('after exact', {notafter, ordinary, after}, {})
capture('patterns and duplicates', {root .. '/wild-*',wild,after}, {root .. '/pack*'})
capture('escaped comma', {comma,ordinary,after}, {comma,package})
capture('empty path entries', {'', ordinary, '', after}, {'',compact})
capture('implicit packages only', {}, {compact,package})
capture('empty options', {}, {})
capture('directories beyond path capacity', {string.rep('x',4500),ordinary}, {string.rep('x',4300)})
for i=1,8 do
  capture('invalidate ' .. i, i % 2 == 0 and {after,ordinary} or {compact,package}, {compact})
end
fn.delete(root,'rf')
fn.writefile({vim.json.encode(rows)}, assert(vim.env.REOVIM_REPORT))
