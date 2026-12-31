local ffi = require('ffi')
ffi.cdef[[
typedef bool (*runtime_probe_callback)(int, char **, bool, void *);
int do_in_path(const char *, const char *, char *, int, runtime_probe_callback, void *);
int do_in_runtimepath(char *, int, runtime_probe_callback, void *);
]]
local fn, root, rows = vim.fn, vim.fn.tempname(), {}
local dirs = { 'first', 'second', 'after', 'notafter', 'with space', 'with,comma' }
local entries = {}
for _, dir in ipairs(dirs) do
  local base = root .. '/' .. dir
  entries[#entries + 1] = fn.escape(base, ',')
  fn.mkdir(base .. '/sub/entry-folder', 'p')
  for _, name in ipairs({ 'entry-a', 'entry-b', 'two words' }) do
    fn.writefile({ dir }, base .. '/sub/' .. name)
  end
end
local paths = table.concat(entries, ',')
vim.o.packpath = ''
local function collect(mode, prefix, name, flags, change_path)
  vim.o.runtimepath = paths
  local hits = {}
  local capture = ffi.cast('runtime_probe_callback', function(n, files, all)
    local group = {}
    for i = 0, n - 1 do
      group[#group + 1] = ffi.string(files[i]):gsub(vim.pesc(root), '<tree>')
    end
    hits[#hits + 1] = { all, group }
    if change_path and #hits == 1 then
      vim.o.runtimepath = entries[2]
      vim.api.nvim_get_runtime_file('sub/entry-a', true)
    end
    return false
  end)
  local query = name and ffi.new('char[?]', #name + 1, name) or nil
  local result
  if mode == 'cached' then
    result = ffi.C.do_in_runtimepath(query, flags, capture, nil)
  else
    result = ffi.C.do_in_path(paths, prefix, query, flags, capture, nil)
  end
  capture:free()
  rows[#rows + 1] = { mode, prefix, name or '<nil>', flags, result, hits }
  return result, hits
end
for _, mode in ipairs({ 'path', 'cached' }) do
  for _, flags in ipairs({ 0, 1, 2, 3, 64, 65, 128, 129, 193, 512, 513 }) do
    for _, name in ipairs({ false, '', 'sub/entry-*', 'sub/entry-b sub/entry-a',
                            'sub/two\\ words', 'missing' }) do
      collect(mode, '', name or nil, flags)
    end
  end
  local status, hits = collect(mode, '', 'sub/entry-a', 1, true)
  assert(status == 1 and #hits == #dirs)
  status, hits = collect(mode, '', 'sub/entry-a', 129)
  assert(status == 1 and #hits == 1 and hits[1][2][1] == '<tree>/after/sub/entry-a')
  status, hits = collect(mode, '', 'missing', 0)
  assert(status == 0 and #hits == 0)
end
local found, matches = collect('path', 'sub/', 'entry-a', 1)
assert(found == 1 and #matches == #dirs)
fn.delete(root, 'rf')
fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
