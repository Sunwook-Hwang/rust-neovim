local reference, candidate = assert(arg[1]), assert(arg[2])

local function read(build, name)
  local file = assert(io.open(build .. '/' .. name, 'rb'))
  local bytes = file:read('*a')
  file:close()
  return bytes
end

for _, name in ipairs({
  'src/nvim/auto/api/private/dispatch_wrappers.generated.h',
  'src/nvim/auto/keysets_defs.generated.h',
  'src/nvim/auto/lua_api_c_bindings.generated.h',
}) do
  assert(read(reference, name) == read(candidate, name), name)
  print(name .. ' matches byte for byte')
end

for _, name in ipairs({ 'exported_funcs_metadata.mpack', 'eval_funcs_metadata.mpack' }) do
  local expected = vim.mpack.decode(read(reference, name))
  local actual = vim.mpack.decode(read(candidate, name))
  assert(vim.deep_equal(expected, actual), name)
  print(name .. ' decoded values match')
end
