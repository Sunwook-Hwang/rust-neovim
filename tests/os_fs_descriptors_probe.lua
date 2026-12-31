local ffi = require('ffi')
ffi.cdef[[
int os_open(const char *, int, int);
int os_close(int);
int os_dup(int);
void *os_fopen(const char *, const char *);
int fclose(void *);
int fgetc(void *);
int fputc(int, void *);
int os_set_cloexec(int);
int os_open_stdin_fd(void);
extern int stdin_fd;
intptr_t os_read(int, bool *, char *, size_t, bool);
intptr_t os_write(int, const char *, size_t, bool);
typedef struct { char *base; size_t len; } ProbeVec;
intptr_t os_readv(int, bool *, ProbeVec *, size_t, bool);
int pipe(int *);
int fcntl(int, int, ...);
]]
local C, uv = ffi.C, vim.uv
local rows = {}
local function record(...) rows[#rows + 1] = { ... } end
local fname = vim.fn.tempname()
local flags = uv.constants
local fd = C.os_open(fname, bit.bor(flags.O_CREAT, flags.O_RDWR, flags.O_TRUNC), 384)
assert(fd >= 0)
record('native errors', C.os_open(nil, flags.O_RDONLY, 0), C.os_close(-1), C.os_dup(-1))
local eof, out = ffi.new('bool[1]', true), ffi.new('char[32]')
record('write empty', tonumber(C.os_write(fd, nil, 0, false)))
record('write file', tonumber(C.os_write(fd, 'a\0b\nc', 5, false)))
local duplicate = C.os_dup(fd)
assert(duplicate >= 0 and duplicate ~= fd)
record('set cloexec', C.os_set_cloexec(duplicate), C.os_set_cloexec(duplicate), C.os_set_cloexec(-1))
if ffi.os ~= 'Windows' then assert(bit.band(C.fcntl(duplicate, 1), 1) == 1) end
record('close duplicate', C.os_close(duplicate))
local saved = C.stdin_fd
C.stdin_fd = fd
assert(C.os_open_stdin_fd() == fd)
C.stdin_fd = -1
local standard = C.os_open_stdin_fd()
record('duplicate stdin', standard >= 0)
if standard >= 0 then C.os_close(standard) end
C.stdin_fd = saved
C.os_close(fd)
fd = C.os_open(fname, flags.O_RDONLY, 0)
for _, cap in ipairs({ 0, 2, 3, 4 }) do
  local n = tonumber(C.os_read(fd, eof, out, cap, false))
  record('read file', n, eof[0], vim.fn.sha256(ffi.string(out, math.max(n, 0))))
end
C.os_close(fd)
record('read empty null', tonumber(C.os_read(-1, eof, nil, 0, false)), eof[0])
record('read bad fd', tonumber(C.os_read(-1, eof, out, 2, false)), eof[0])
record('write bad fd', tonumber(C.os_write(-1, out, 2, false)))
for _, mode in ipairs({ 'r', 'rb', 'r+', 'a', 'ab', 'a+', 'w', 'wb', 'w+' }) do
  local stream = C.os_fopen(fname, mode)
  assert(stream ~= nil)
  local c = mode:sub(1, 1) == 'r' and C.fgetc(stream) or C.fputc(120, stream)
  record('stdio', mode, c, C.fclose(stream), uv.fs_stat(fname).size)
end
assert(uv.fs_unlink(fname))
assert(C.os_fopen(fname, 'r') == nil)
if ffi.os ~= 'Windows' then
  local fds = ffi.new('int[2]')
  assert(C.pipe(fds) == 0)
  for i = 0, 1 do
    assert(C.fcntl(fds[i], 4, ffi.new('int', bit.bor(C.fcntl(fds[i], 3), flags.O_NONBLOCK))) == 0)
  end
  record('empty nonblocking pipe', tonumber(C.os_read(fds[0], eof, out, 4, true)), eof[0])
  assert(C.os_write(fds[1], 'abcdef', 6, true) == 6)
  local vec = ffi.new('ProbeVec[3]')
  local p = ffi.cast('char *', out)
  vec[0].base, vec[0].len = p, 0
  vec[1].base, vec[1].len = p, 4
  vec[2].base, vec[2].len = p + 4, 4
  local n = tonumber(C.os_readv(fds[0], eof, vec, 3, true))
  record('readv short', n, ffi.string(out, n), eof[0], tonumber(vec[2].len), tonumber(vec[2].base - p))
  local large = string.rep('x', 1024 * 1024)
  local written = tonumber(C.os_write(fds[1], large, #large, true))
  assert(written > 0 and written < #large)
  record('write full pipe', tonumber(C.os_write(fds[1], 'x', 1, true)))
  C.os_close(fds[1])
  local drain = ffi.new('char[?]', written + 1)
  n = tonumber(C.os_read(fds[0], eof, drain, written + 1, true))
  record('read to EOF', n == written, eof[0])
  record('readv EOF', tonumber(C.os_readv(fds[0], eof, vec, 3, true)), eof[0])
  C.os_close(fds[0])
end
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
