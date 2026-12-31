-- Run the same script on the C and Rust bindings with a clean editor.
-- Set RVI_LUV_TEST_RENAME_WATCH=1 where kernel file notifications are available.
local uv = require('luv')
local rows, handles = {}, {}
local dir = assert(uv.fs_mkdtemp(vim.fn.tempname() .. '-luv-XXXXXX'))
local file, renamed, missing = dir .. '/input', dir .. '/renamed', dir .. '/missing'
local fd, child

local function pack(...)
  return { n = select('#', ...), ... }
end

local function wait_for(label, ready)
  assert(vim.wait(3000, ready, 1), label .. ' did not complete')
end

local function track(handle)
  handles[#handles + 1] = assert(handle)
  return handle
end

local function async(start)
  local result, fast
  local request = pack(start(function(...)
    result, fast = pack(...), vim.in_fast_event()
  end))
  assert(request.n == 1 and type(request[1]) == 'userdata' and result == nil)
  wait_for('filesystem request', function()
    return result ~= nil
  end)
  assert(fast)
  return result, request[1]
end

local function error_result(result, expected, callback)
  if callback then
    assert(result.n == 1 and result[1] == expected)
  else
    assert(result.n == 3 and result[1] == nil and result[2] == expected and result[3] == 'ENOENT')
  end
  return { result.n, (result[callback and 1 or 2]:gsub(vim.pesc(dir), '<tmp>')) }
end

local function filesystem()
  local enoent = 'ENOENT: no such file or directory: '
  local absent = pack(uv.fs_access(missing, 'R'))
  local async_absent = async(function(cb) return uv.fs_access(missing, 'R', cb) end)
  assert(absent.n == 1 and absent[1] == false)
  assert(async_absent.n == 2 and async_absent[1] == nil and async_absent[2] == false)
  rows[#rows + 1] = { 'access', absent.n, absent[1], async_absent.n, async_absent[2] }

  local sync_stat = error_result(pack(uv.fs_stat(missing)), enoent .. missing)
  local async_stat = error_result(async(function(cb) return uv.fs_stat(missing, cb) end), enoent .. missing, true)
  local rename_error = enoent .. missing .. ' -> ' .. renamed
  local sync_rename = error_result(pack(uv.fs_rename(missing, renamed)), rename_error)
  local async_rename = error_result(async(function(cb) return uv.fs_rename(missing, renamed, cb) end), rename_error, true)
  rows[#rows + 1] = { 'fs-errors', sync_stat, async_stat, sync_rename, async_rename }

  local opened = pack(uv.fs_open(file, 'w+', 384))
  assert(opened.n == 1 and type(opened[1]) == 'number')
  fd = opened[1]
  local write = async(function(cb) return uv.fs_write(fd, { 'ab', '\0cd' }, 0, cb) end)
  local read = pack(uv.fs_read(fd, 16, 0))
  local stat = async(function(cb) return uv.fs_fstat(fd, cb) end)
  assert(write.n == 2 and write[1] == nil and write[2] == 5)
  assert(read.n == 1 and read[1] == 'ab\0cd')
  assert(stat.n == 2 and stat[1] == nil and stat[2].size == 5 and stat[2].type == 'file')
  local close = pack(uv.fs_close(fd))
  assert(close.n == 1 and close[1] == true)
  fd = nil
  rows[#rows + 1] = { 'file', opened.n, write.n, write[2], read.n, read[1], stat.n, stat[2].type, stat[2].size, close.n, close[1] }

  local scan, request = async(function(cb) return uv.fs_scandir(dir, cb) end)
  assert(scan.n == 2 and scan[1] == nil and rawequal(scan[2], request))
  local entry = pack(uv.fs_scandir_next(request))
  local eof = pack(uv.fs_scandir_next(request))
  assert(entry.n == 2 and entry[1] == 'input' and entry[2] == 'file' and eof.n == 0)
  rows[#rows + 1] = { 'scandir', scan.n, entry.n, entry[1], entry[2], eof.n }
end

local function watch_rename()
  if vim.env.RVI_LUV_TEST_RENAME_WATCH ~= '1' then
    local rename = pack(uv.fs_rename(file, renamed))
    assert(rename.n == 1 and rename[1] == true)
    rows[#rows + 1] = { 'rename', rename.n, rename[1] }
    return
  end

  local watcher = track(uv.new_fs_event())
  local observed
  assert(watcher:start(dir, {}, function(...)
    local result = pack(...)
    assert(result.n == 3 and result[1] == nil and vim.in_fast_event())
    if result[3].rename and (result[2] == nil or result[2] == 'input' or result[2] == 'renamed') then
      observed = { result.n, result[3].rename }
    end
  end) == 0)
  assert(watcher:is_active() and watcher:getpath() == dir)
  assert(uv.fs_rename(file, renamed) == true)
  wait_for('rename notification', function() return observed ~= nil end)
  assert(watcher:stop() == 0 and not watcher:is_active())
  rows[#rows + 1] = { 'rename-watch', observed[1], observed[2] }
end

local function process()
  local input, output = track(uv.new_pipe(false)), track(uv.new_pipe(false))
  local chunks = {}
  local exited, wrote, shut, eof
  local spawned = pack(uv.spawn('/bin/sh', {
    args = { '-c', '/bin/cat; exit 7' },
    stdio = { input, output },
  }, function(...)
    exited = pack(...)
    assert(vim.in_fast_event())
  end))
  assert(spawned.n == 2 and type(spawned[2]) == 'number' and spawned[2] > 0)
  child = track(spawned[1])
  assert(child:get_pid() == spawned[2] and output:is_readable() and input:is_writable())
  local started = pack(output:read_start(function(...)
    local result = pack(...)
    assert(vim.in_fast_event())
    if result.n == 0 then
      eof = result.n
    else
      assert(result.n == 2 and result[1] == nil and type(result[2]) == 'string')
      chunks[#chunks + 1] = result[2]
    end
  end))
  assert(started.n == 1 and started[1] == 0)

  local write = pack(input:write({ 'ab', '\0cd' }, function(...)
    wrote = pack(...)
    assert(vim.in_fast_event())
    local shutdown = pack(input:shutdown(function(...)
      shut = pack(...)
      assert(vim.in_fast_event())
    end))
    assert(shutdown.n == 1 and type(shutdown[1]) == 'userdata')
  end))
  assert(write.n == 1 and type(write[1]) == 'userdata')
  wait_for('pipe and child exit', function()
    return exited and wrote and shut and eof ~= nil
  end)
  child = nil
  assert(exited.n == 2 and exited[1] == 7 and exited[2] == 0)
  assert(wrote.n == 1 and wrote[1] == nil and shut.n == 1 and shut[1] == nil)
  local payload = table.concat(chunks)
  assert(payload == 'ab\0cd')
  rows[#rows + 1] = { 'process-pipe', spawned.n, started.n, wrote.n, shut.n, payload, eof, exited.n, exited[1], exited[2] }
end

local ok, err = xpcall(function()
  filesystem()
  watch_rename()
  if jit.os == 'Windows' then
    rows[#rows + 1] = { 'process-pipe', 'skipped: POSIX shell required' }
  else
    process()
  end
end, debug.traceback)

if fd then uv.fs_close(fd) end
if child then child:kill('sigkill') end
local closed = 0
for _, handle in ipairs(handles) do
  handle:close(function() closed = closed + 1 end)
end
if #handles > 0 then
  wait_for('handle closes', function() return closed == #handles end)
end
uv.fs_unlink(file)
uv.fs_unlink(renamed)
assert(uv.fs_rmdir(dir))
assert(ok, err)
io.stdout:write(vim.json.encode(rows) .. '\n')
