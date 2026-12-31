local ffi = require('ffi')
assert(ffi.os == 'Windows', 'This probe exercises native Windows shell links and junctions')
ffi.cdef[[
char *os_resolve_shortcut(const char *);
bool os_is_reparse_point_include(const char *);
void xfree(void *);
]]
local C, uv = ffi.C, vim.uv
local rows = {}
local function record(...) rows[#rows + 1] = { ... } end
local root = vim.fn.tempname()
assert(uv.fs_mkdir(root, 448))
local target = root .. '/d-λ'
local junction = root .. '/junction'
assert(uv.fs_mkdir(target, 448))
assert(uv.fs_symlink(target, junction, { dir = true, junction = true }))
local link, file = root .. '/example.LnK', target .. '/file.txt'
assert(vim.fn.writefile({ 'file' }, file) == 0)
assert(vim.fn.writefile({ 'invalid' }, root .. '/invalid.lnk') == 0)
local result = vim.system({
  'powershell.exe', '-NoProfile', '-NonInteractive', '-Command',
  '$s=(New-Object -ComObject WScript.Shell).CreateShortcut($env:REOVIM_TEST_LINK);'
    .. '$s.TargetPath=$env:REOVIM_TEST_TARGET; $s.Save()',
}, { env = { REOVIM_TEST_LINK = link, REOVIM_TEST_TARGET = file }, text = true }):wait()
assert(result.code == 0, result.stderr)
for _, item in ipairs({ false, '', '.lnk', file, root .. '/missing.lnk', root .. '/invalid.lnk', link }) do
  local path = C.os_resolve_shortcut(item or nil)
  local resolved = path ~= nil
  if resolved then
    assert(vim.fs.normalize(ffi.string(path)):lower() == vim.fs.normalize(file):lower())
    C.xfree(path)
  end
  assert(resolved == (item == link))
  record('shortcut', resolved)
end
for _, case in ipairs({
  { '', false }, { target, false }, { file, false }, { junction, true },
  { junction .. '/file.txt', true }, { junction .. '\\missing', true },
  { root .. '/missing', false }, { root .. '/missing/again', false },
  { string.rep('a', 261), false },
}) do
  local reparse = C.os_is_reparse_point_include(case[1])
  assert(reparse == case[2])
  record('reparse', reparse)
end
assert(uv.fs_rmdir(junction))
assert(vim.fn.delete(root, 'rf') == 0)
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
