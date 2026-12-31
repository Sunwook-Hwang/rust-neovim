-- Run with either the upstream or Rust editor using --clean -l.
local uv = vim.uv
local key = 'NVIM_W5_OS_PARITY'
local previous = vim.env[key]
local previous_cwd = assert(uv.cwd())
local root = assert(uv.fs_mkdtemp(vim.fn.tempname() .. '-λ-XXXXXX'))
local ok, error_message = xpcall(function()
  vim.env[key] = nil
  assert(vim.fn.getenv(key) == vim.NIL)
  local text = string.rep('λ value ', 40)
  vim.fn.setenv(key, text)
  assert(vim.env[key] == text)
  assert(vim.fn.getenv(key) == text)
  vim.fn.setenv(key, '')
  assert(vim.fn.getenv(key) == vim.NIL)

  vim.cmd.cd(vim.fn.fnameescape(root))
  assert(vim.fn.getcwd() == assert(uv.cwd()))
  assert(uv.fs_realpath(vim.fn.getcwd()) == assert(uv.fs_realpath(root)))
  assert(not pcall(vim.cmd.cd, vim.fn.fnameescape(root .. '/missing')))
  assert(vim.fn.getcwd() == assert(uv.cwd()))

  local start = vim.fn.reltime()
  assert(vim.fn.reltimefloat(vim.fn.reltime(start)) >= 0)
  local candidates = jit.os == 'OSX' and { 'libSystem.B.dylib' }
    or (jit.os == 'Windows' and { 'msvcrt.dll' } or { 'libc.so.6', 'libc.so', '' })
  local name
  for _, candidate in ipairs(candidates) do
    local loaded, value = pcall(vim.fn.libcallnr, candidate, 'atoi', '17')
    if loaded and value == 17 then
      name = candidate
      break
    end
  end
  assert(name, 'system C library was not found')
  for _, call in ipairs({
    { name, 'nvim_missing_w5_symbol' },
    { root .. '/nvim_missing_w5_library', 'atoi' },
  }) do
    local found, diagnostic = pcall(vim.fn.libcallnr, call[1], call[2], '17')
    assert(not found and tostring(diagnostic):find('dlerror', 1, true), tostring(diagnostic))
  end
  local parser_loaded, parser_error =
    pcall(vim.treesitter.language.add, 'w5_missing', { path = root .. '/w5_missing.so' })
  assert(not parser_loaded and tostring(parser_error):find('uv_dlopen', 1, true), tostring(parser_error))
  assert(vim.fn.libcallnr(name, 'atoi', '-23') == -23)
end, debug.traceback)
vim.cmd.cd(vim.fn.fnameescape(previous_cwd))
vim.env[key] = previous
assert(uv.fs_rmdir(root))
assert(ok, error_message)
