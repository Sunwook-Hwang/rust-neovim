local ffi = require('ffi')
ffi.cdef[[
typedef struct { int fd; char *buffer, *read_pos, *write_pos; bool wr, eof, nonblocking; uint64_t bytes_read; } ProbeFile;
int file_open(ProbeFile *, const char *, int, int);
int file_open_fd(ProbeFile *, int, int);
int file_open_stdin(ProbeFile *);
void file_open_buffer(ProbeFile *, char *, size_t);
int file_close(ProbeFile *, bool);
int file_fsync(ProbeFile *);
int file_flush(ProbeFile *);
intptr_t file_read(ProbeFile *, char *, size_t);
char *file_try_read_buffered(ProbeFile *, size_t);
intptr_t file_write(ProbeFile *, const char *, size_t);
intptr_t file_skip(ProbeFile *, size_t);
extern int stdin_fd;
int pipe(int *);
int fcntl(int, int, ...);
int os_close(int);
intptr_t os_write(int, const char *, size_t, bool);
]]
local C, uv = ffi.C, vim.uv
local report = vim.env.REOVIM_REPORT
local rows = {}
local function record(...) rows[#rows + 1] = { ... } end
local root = vim.fn.tempname()
assert(uv.fs_mkdir(root, 448))
local path = root .. '/test'
local payload = ('\0λa\nBCxyz'):rep(1600)
local original = ffi.new('char[?]', #payload)
ffi.copy(original, payload, #payload)
local out = ffi.new('char[?]', #payload + 512)
local file = ffi.new('ProbeFile[1]')
local function state()
  local f = file[0]
  local used = f.write_pos ~= nil and tonumber(f.write_pos - f.read_pos) or 0
  return { f.wr, f.eof, f.nonblocking, tonumber(f.bytes_read), used, f.fd >= 0 }
end
local function buffered(size)
  local ptr = C.file_try_read_buffered(file, size)
  if ptr == nil then return false end
  return vim.fn.sha256(ffi.string(ptr, size))
end
local function read(size)
  local n = tonumber(C.file_read(file, out, size))
  return { n, n >= 0 and vim.fn.sha256(ffi.string(out, n)) or false }
end
for _, size in ipairs({ 0, 1, 4095, 4096, #payload }) do
  C.file_open_buffer(file, original, size)
  record('borrowed start', size, state())
  for _, n in ipairs({ 0, 1, 7, 4095, 4 }) do
    record('borrowed in place', n, buffered(n), state())
    record('borrowed read', n, read(n), state())
    record('borrowed skip', n, tonumber(C.file_skip(file, n)), state())
  end
  record('borrowed close', C.file_close(file, true))
end
for _, create in ipairs({ 2, 16, 32, 64 }) do
  local opened = C.file_open(file, path, create, 384)
  record('open', create, opened)
  if opened == 0 then
    for _, n in ipairs({ 0, 1, 4094, 1, 4096, 4097 }) do
      local data = n ~= 0 and original or nil
    record('write', n, tonumber(C.file_write(file, data, n)), state())
    end
    record('flush', C.file_flush(file), state(), C.file_fsync(file), C.file_close(file, true))
  end
end
local fd = assert(uv.fs_open(path, 'w', 384))
assert(uv.fs_write(fd, payload, -1))
assert(uv.fs_close(fd))
for _, first in ipairs({ 0, 1, 4095, 4096, 4097, #payload + 20 }) do
  assert(C.file_open(file, path, 1, 0) == 0)
  record('file read', first, read(first), state())
  record('file in place', 3, buffered(3), state())
  for _, n in ipairs({ 2, 4096, 30000, 1 }) do
    record('file skip', n, tonumber(C.file_skip(file, n)), state())
  end
  record('close reader', C.file_flush(file), C.file_fsync(file), C.file_close(file, true))
end
local nested = root .. '/new/dir/path'
record('mkdir', C.file_open(file, nested, 258, 384), state())
if file[0].fd >= 0 then record('mkdir close', C.file_close(file, false)) end
for _, flag in ipairs({ 0, 2, 16, 64 }) do
  local status = C.file_open(file, root, flag, 384)
  record('open directory', flag, status)
  if status == 0 then C.file_close(file, false) end
end
if ffi.os ~= 'Windows' then
  for _, flag in ipairs({ 1, 4 }) do
    local stale = assert(uv.fs_open(path, 'r', 0))
    assert(uv.fs_close(stale))
    assert(C.file_open_fd(file, stale, flag) == 0)
    if flag == 1 then
      record('read error', read(1), tonumber(C.file_skip(file, 4)), state())
    else
      record('buffer before error', tonumber(C.file_write(file, original, 7)), state())
      record('flush error', C.file_flush(file), state())
      record('direct write error', tonumber(C.file_write(file, original, 4096)), state())
      record('sync error', C.file_fsync(file), state())
    end
    record('close invalid fd', C.file_close(file, true))
  end
  local fds = ffi.new('int[2]')
  assert(C.pipe(fds) == 0)
  assert(C.fcntl(fds[0], 4, ffi.new('int', bit.bor(C.fcntl(fds[0], 3), uv.constants.O_NONBLOCK))) == 0)
  local saved = C.stdin_fd
  C.stdin_fd = fds[0]
  assert(C.file_open_stdin(file) == 0)
  record('nonblocking empty read', read(8), state())
  assert(C.os_write(fds[1], 'abcde', 5, false) == 5)
  record('nonblocking skip', tonumber(C.file_skip(file, 3)), state())
  record('nonblocking buffered', buffered(2), state())
  record('nonblocking empty skip', tonumber(C.file_skip(file, 8)), state())
  assert(C.os_write(fds[1], '123456789', 9, false) == 9)
  record('nonblocking short read', read(20), state())
  assert(C.os_close(fds[1]) == 0)
  record('nonblocking eof', read(20), state())
  record('close stdin', C.file_close(file, false))
  C.stdin_fd = saved
end
assert(vim.fn.delete(root, 'rf') == 0)
vim.fn.writefile({ vim.json.encode(rows) }, assert(report))
