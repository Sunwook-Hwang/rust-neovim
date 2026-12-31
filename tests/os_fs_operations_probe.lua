local ffi = require('ffi')
ffi.cdef('typedef ' .. (ffi.os == 'Windows' and 'uint8_t' or 'uint32_t') .. ' ProbeOwner;')
ffi.cdef[[
int os_dirname(char *, size_t);
int os_exepath(char *, size_t *);
int os_copy(const char *, const char *, int);
int os_fsync(int);
int os_setperm(const char *, int);
int os_chown(const char *, ProbeOwner, ProbeOwner);
int os_fchown(int, ProbeOwner, ProbeOwner);
int os_file_settime(const char *, double, double);
int os_rename(const char *, const char *);
int os_mkdir(const char *, int);
int os_mkdir_recurse(const char *, int, char **, char **);
int os_file_mkdir(char *, int);
int os_mkdtemp(const char *, char *);
int os_rmdir(const char *);
bool os_scandir(void *, const char *);
const char *os_scandir_next(void *);
void os_closedir(void *);
int os_remove(const char *);
char *os_realpath(const char *, char *, size_t);
void xfree(void *);
]]
local C, uv = ffi.C, vim.uv
local rows = {}
local function record(...) rows[#rows + 1] = { ... } end
local root = vim.fn.tempname()
assert(uv.fs_mkdir(root, 448))
local p = function(name) return root .. '/' .. name end
local function relative(path)
  return path and (path:sub(1, #root) == root and '<root>' .. path:sub(#root + 1) or path) or false
end
local function scan(path)
  local dir = ffi.new('union { long double alignment; char bytes[4096]; }[1]')
  if not C.os_scandir(dir, path) then return false end
  local list = {}
  while true do
    local entry = C.os_scandir_next(dir)
    if entry == nil then break end
    list[#list + 1] = ffi.string(entry)
  end
  C.os_closedir(dir)
  table.sort(list)
  return list
end
local function recursive(path)
  local failed, first = ffi.new('char *[1]'), ffi.new('char *[1]')
  local ret = C.os_mkdir_recurse(path, 448, failed, first)
  record('mkdirp', ret, relative(failed[0] ~= nil and ffi.string(failed[0])),
         relative(first[0] ~= nil and ffi.string(first[0])))
  C.xfree(failed[0])
  C.xfree(first[0])
end
local cwd_buf = ffi.new('char[65536]')
assert(C.os_dirname(cwd_buf, 65536) == 1)
assert(ffi.string(cwd_buf) == uv.cwd())
local exelen = ffi.new('size_t[1]', 65536)
assert(C.os_exepath(cwd_buf, exelen) == 0)
assert(ffi.string(cwd_buf, exelen[0]) == uv.exepath())
record('empty scan', scan(root), scan(p('missing')))
record('mkdir', C.os_mkdir(p('dir'), 448), C.os_mkdir(p('dir'), 448))
recursive(p('deep/one/two///'))
recursive(p('deep/one/two///'))
local fname = p('parents/a/file')
local mutable = ffi.new('char[?]', #fname + 1, fname)
record('file parent', C.os_file_mkdir(mutable, 448), ffi.string(mutable) == fname,
       uv.fs_stat(p('parents/a')).type)
local fd = assert(uv.fs_open(p('x'), 'w+', 384))
assert(uv.fs_write(fd, 'data', 0))
recursive(p('x/no/child'))
record('sync', C.os_fsync(fd), C.os_fsync(-1))
local unchanged = ffi.cast('ProbeOwner', -1)
record('owners', C.os_chown(p('x'), unchanged, unchanged), C.os_fchown(fd, unchanged, unchanged),
       C.os_chown(p('missing'), unchanged, unchanged), C.os_fchown(-1, unchanged, unchanged))
assert(uv.fs_close(fd))
record('permissions', C.os_setperm(p('x'), 420), C.os_setperm(p('absent'), 420))
record('time', C.os_file_settime(p('x'), 120, 122), uv.fs_stat(p('x')).mtime.sec,
       C.os_file_settime(p('absent'), 120, 122))
record('copy', C.os_copy(p('x'), p('y'), 0), C.os_copy(p('x'), p('y'), 1),
       C.os_copy(p('absent'), p('y'), 0), vim.fn.readfile(p('y')))
record('rename', C.os_rename(p('y'), p('z')), C.os_rename(p('y'), p('z')))
record('populated scan', scan(root))
local tmpout = ffi.new('char[65536]')
assert(C.os_mkdtemp(p('m-XXXXXX'), tmpout) == 0)
record('temp', ffi.string(tmpout):sub(1, #root + 3) == p('m-'),
       uv.fs_stat(ffi.string(tmpout)).type, C.os_rmdir(tmpout), C.os_mkdtemp(p('invalid'), tmpout))
for _, path in ipairs({ p('x'), p('deep/../x'), root, p('missing') }) do
  local expected = uv.fs_realpath(path)
  for _, cap in ipairs({ 1, 3, 65000 }) do
    local out = ffi.new('char[?]', cap)
    local ptr = C.os_realpath(path, out, cap)
    local owned = C.os_realpath(path, nil, cap)
    if expected then
      assert(ptr == ffi.cast('char *', out) and ffi.string(ptr) == expected:sub(1, cap - 1))
      assert(ffi.string(owned) == ffi.string(ptr))
    else
      assert(ptr == nil and owned == nil)
    end
    record('realpath', cap, ptr ~= nil)
    C.xfree(owned)
  end
end
record('remove', C.os_remove(p('z')), C.os_remove(p('z')), C.os_rmdir(p('dir')), C.os_rmdir(root))
vim.fn.delete(root, 'rf')
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
