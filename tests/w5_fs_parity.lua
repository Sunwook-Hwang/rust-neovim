local fn, uv = vim.fn, vim.uv
local root = fn.tempname()
local function path(name)
  return root .. '/' .. name
end

local ok, result = xpcall(function()
  assert(fn.mkdir(path('inner/path'), 'p', 448) == 1)
  assert(fn.writefile({ 'alpha', 'beta' }, path('inner/path/data')) == 0)
  local file = path('inner/path/data')
  local moved = path('inner/path/moved')
  local rows = {
    { fn.getftype(file), fn.getfsize(file), fn.filereadable(file), fn.filewritable(file) },
    { fn.getftype(path('absent')), fn.getfsize(path('absent')), fn.filereadable(path('absent')) },
    { fn.getftype(path('inner')), fn.isdirectory(path('inner')), fn.filewritable(path('inner')) },
  }
  rows[#rows + 1] = { fn.setfperm(file, 'rw-------'), fn.getfperm(file) }
  rows[#rows + 1] = { fn.rename(file, moved), fn.rename(file, moved), fn.readfile(moved) }
  local names = fn.readdir(path('inner/path'))
  assert(vim.deep_equal(names, { 'moved' }))
  rows[#rows + 1] = names
  if fn.has('win32') == 0 then
    assert(uv.fs_symlink(path('absent'), path('dangling')))
    rows[#rows + 1] = { fn.getftype(path('dangling')), fn.filereadable(path('dangling')) }
  end
  rows[#rows + 1] = { fn.delete(moved), fn.delete(moved), fn.readdir(path('inner/path')) }
  return rows
end, debug.traceback)
fn.delete(root, 'rf')
assert(ok, result)
fn.writefile({ vim.json.encode(result) }, assert(vim.env.REOVIM_REPORT))
