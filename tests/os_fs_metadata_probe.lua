local ffi = require('ffi')
ffi.cdef[[
typedef struct { uint64_t fields[12]; long times[8]; } ProbeStat;
typedef struct { uint64_t inode, device; } ProbeFileID;
bool os_fileinfo(const char *, ProbeStat *);
bool os_fileinfo_link(const char *, ProbeStat *);
bool os_fileinfo_fd(int, ProbeStat *);
void os_fileinfo_id(const ProbeStat *, ProbeFileID *);
bool os_fileinfo_id_equal(const ProbeStat *, const ProbeStat *);
uint64_t os_fileinfo_inode(const ProbeStat *);
uint64_t os_fileinfo_size(const ProbeStat *);
uint64_t os_fileinfo_hardlinks(const ProbeStat *);
uint64_t os_fileinfo_blocksize(const ProbeStat *);
bool os_fileid(const char *, ProbeFileID *);
bool os_fileid_equal(const ProbeFileID *, const ProbeFileID *);
bool os_fileid_equal_fileinfo(const ProbeFileID *, const ProbeStat *);
int os_getperm(const char *);
bool os_path_exists(const char *);
bool os_isdir(const char *);
bool os_isrealdir(const char *);
bool os_file_owned(const char *);
bool os_file_is_readable(const char *);
int os_file_is_writable(const char *);
]]
local C, uv = ffi.C, vim.uv
local rows = {}
local root = vim.fn.tempname()
assert(uv.fs_mkdir(root, 448))
local function path(name) return root .. '/' .. name end
local function output()
  local info = ffi.new('ProbeStat[1]')
  ffi.fill(info, ffi.sizeof(info), 0xaa)
  return info
end
local fd = assert(uv.fs_open(path('multi'), 'w+', 384))
assert(uv.fs_write(fd, 'line one\nline two\n', 0))
local names = { 'multi', 'dir', 'missing', '' }
assert(uv.fs_mkdir(path('dir'), 448))
if ffi.os ~= 'Windows' then
  assert(uv.fs_link(path('multi'), path('hard')))
  for _, entry in ipairs({ {'multi', 'sym'}, {'dir', 'symdir'}, {'absent', 'broken'} }) do
    assert(uv.fs_symlink(entry[1], path(entry[2])))
  end
  vim.list_extend(names, { 'hard', 'sym', 'symdir', 'broken' })
end
local by_fd = output()
assert(C.os_fileinfo_fd(fd, by_fd))
local ref = ffi.new('ProbeFileID[1]')
C.os_fileinfo_id(by_fd, ref)
for _, name in ipairs(names) do
  local file = path(name)
  local id = ffi.new('ProbeFileID[1]')
  ffi.fill(id, ffi.sizeof(id), 0x55)
  local found = C.os_fileid(file, id)
  rows[#rows + 1] = { name, C.os_getperm(file), C.os_path_exists(file), C.os_isdir(file),
    C.os_isrealdir(file), C.os_file_owned(file), C.os_file_is_readable(file),
    C.os_file_is_writable(file), found, C.os_fileid_equal(ref, id) }
  if not found then assert(ffi.string(id, ffi.sizeof(id)) == string.rep('U', ffi.sizeof(id))) end
  for _, lookup in ipairs({ C.os_fileinfo, C.os_fileinfo_link }) do
    local info = output()
    local ok = lookup(file, info)
    if not ok then assert(ffi.string(info, ffi.sizeof(info)) == string.rep('\0', ffi.sizeof(info))) end
    local iid = ffi.new('ProbeFileID[1]')
    C.os_fileinfo_id(info, iid)
    assert(iid[0].inode == C.os_fileinfo_inode(info))
    assert(C.os_fileinfo_id_equal(info, by_fd) == C.os_fileid_equal_fileinfo(ref, info))
    rows[#rows + 1] = { ok, C.os_fileid_equal(id, iid), C.os_fileid_equal_fileinfo(ref, info),
      tonumber(C.os_fileinfo_size(info)), tonumber(C.os_fileinfo_hardlinks(info)),
      tonumber(C.os_fileinfo_blocksize(info)) }
  end
end
for _, test in ipairs({ C.os_fileinfo, C.os_fileinfo_link }) do
  local info = output()
  assert(not test(nil, info))
  assert(ffi.string(info, ffi.sizeof(info)) == string.rep('\0', ffi.sizeof(info)))
end
assert(uv.fs_close(fd))
local stale = output()
assert(not C.os_fileinfo_fd(-1, stale))
assert(ffi.string(stale, ffi.sizeof(stale)) == string.rep('\0', ffi.sizeof(stale)))
rows[#rows + 1] = { 'null', C.os_getperm(nil), C.os_path_exists(nil) }
vim.fn.delete(root, 'rf')
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
