local ffi = require('ffi')
ffi.cdef[[
typedef bool (*path_message_cb)(int, char **, bool, void *);
int do_in_path(const char *, const char *, char *, int, path_message_cb, void *);
int do_in_runtimepath(char *, int, path_message_cb, void *);
]]
local root, fn, rows = vim.fn.tempname(), vim.fn, {}
fn.mkdir(root .. '/plugin', 'p')
fn.writefile({ 'test' }, root .. '/plugin/existing.vim')
vim.o.runtimepath, vim.o.packpath = root, ''
local callback = ffi.cast('path_message_cb', function() return true end)
local function run(mode, prefix, pat, flags)
  local name = ffi.new('char[?]', #pat + 1, pat)
  if mode == 'cached' then
    return ffi.C.do_in_runtimepath(name, flags, callback, nil)
  end
  return ffi.C.do_in_path(root, prefix, name, flags, callback, nil)
end
for _, mode in ipairs({ 'path', 'cached' }) do
  for _, v in ipairs({ 0, 2, 11 }) do
    for _, prefix in ipairs(mode == 'path' and { '', 'plugin/' } or { '' }) do
      local log = root .. '/verbose-' .. (#rows + 1)
      vim.o.verbosefile, vim.o.verbose = log, v
      local result = run(mode, prefix, 'absent.vim', 0)
      vim.o.verbose, vim.o.verbosefile = 0, ''
      local lines = {}
      if fn.filereadable(log) == 1 then
        for _, line in ipairs(fn.readfile(log)) do
          if line:find('Searching for', 1, true) or line:find('not found in', 1, true) then
            lines[#lines + 1] = line:gsub(vim.pesc(root), '<tree>')
          end
        end
      end
      assert(result == 0 and (v == 0 or #lines > 0))
      rows[#rows + 1] = { mode, v, prefix, lines }
    end
  end
  vim.v.errmsg = ''
  local ok, result = pcall(run, mode, '', 'missing-diagnostic.vim', 4)
  local msg = vim.v.errmsg:gsub(vim.pesc(root), '<tree>')
  assert(msg:find('missing%-diagnostic%.vim') or tostring(result):find('missing%-diagnostic%.vim'))
  rows[#rows + 1] = { mode, ok, msg, ok and result or tostring(result):match('E%d+:.*') }
end
callback:free()
fn.delete(root, 'rf')
fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
