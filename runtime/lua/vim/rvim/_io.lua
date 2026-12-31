-- Processes and files for `vim.rvim.sessions`, from coroutines of `vim._async`: nothing here blocks input.
local async = require('vim._async')
local uv = vim.uv
local M = {}

--- Runs `work` as a coroutine. `callback` gets an error, or nil and the results.
--- @param work async fun(): ...: any
--- @param callback? fun(err: string?, ...: any)
function M.start(work, callback)
  async.run(work, function(...)
    local results = vim.F.pack_len(...)
    -- Not in the coroutine: an error of the callback is not one of `work`.
    vim.schedule(function()
      if callback then
        callback(vim.F.unpack_len(results))
      elseif results[1] then
        vim.notify('rvim sessions: ' .. results[1], vim.log.levels.ERROR)
      end
    end)
  end)
end

--- Waits for `fun`, which calls its last argument once, from anywhere.
--- @async
--- @param fun fun(done: fun(...: any))
--- @return any ...
function M.wait(fun)
  return async.await(1, function(done)
    fun(vim.schedule_wrap(done))
  end)
end

--- @async
--- @param ms integer
function M.sleep(ms)
  M.wait(function(done)
    vim.defer_fn(done, ms)
  end)
end

--- Like `pcall()`, for work that waits.
--- @async
--- @param work async fun(): any
--- @return string? err
--- @return any result
function M.try(work)
  return M.wait(function(done)
    async.run(work, done)
  end)
end

--- Does `work` for all items at the same time.
--- @async
--- @generic T
--- @param items T[]
--- @param work async fun(item: T)
function M.each(items, work)
  if #items == 0 then
    return
  end
  local left, failed = #items, nil --- @type integer, string?
  M.wait(function(done)
    for _, item in ipairs(items) do
      async.run(function()
        work(item)
      end, function(err)
        left, failed = left - 1, failed or err
        if left == 0 then
          done()
        end
      end)
    end
  end)
  if failed then
    error(failed, 0)
  end
end

--- Runs a program to its end. One that cannot be started has the code 127, as in a shell.
--- @async
--- @param command string[]
--- @param opts vim.SystemOpts?
--- @return vim.SystemCompleted
function M.run(command, opts)
  return M.wait(function(done)
    local ok, err = pcall(vim.system, command, vim.tbl_extend('keep', opts or {}, { timeout = 5000 }), done)
    if not ok then
      done({ code = 127, signal = 0, stdout = '', stderr = tostring(err) })
    end
  end)
end

--- `uv.fs_<name>(...)`.
--- @async
--- @param name string
--- @param ... any
--- @return string? err
--- @return any result
function M.fs(name, ...)
  local args = vim.F.pack_len(...)
  return M.wait(function(done)
    args[args.n + 1] = done
    uv['fs_' .. name](unpack(args, 1, args.n + 1))
  end)
end

--- @async
--- @param file string
--- @return string? content nil if it cannot be read.
function M.read(file)
  local err, fd = M.fs('open', file, 'r', 0)
  if err then
    return
  end
  local parts = {} --- @type string[]
  repeat
    local failed, part = M.fs('read', fd, 65536, -1)
    parts[#parts + 1] = part
  until failed or part == ''
  M.fs('close', fd)
  return table.concat(parts)
end

--- Writes a file for the user alone. It is on the disk when this returns.
--- @async
--- @param file string
--- @param flags string As for `uv.fs_open()`.
--- @param text string
--- @return string? err
function M.write(file, flags, text)
  local err, fd = M.fs('open', file, flags, tonumber('600', 8))
  if err then
    return err
  end
  local written --- @type integer?
  err, written = M.fs('write', fd, text, -1)
  if not err and written ~= #text then
    err = 'the disk is full'
  end
  err = err or M.fs('fsync', fd)
  return (M.fs('close', fd)) or err
end

--- Puts a whole file in the place of another one.
--- @async
--- @param file string
--- @param text string
function M.replace(file, text)
  local new = ('%s.%d-%d'):format(file, uv.os_getpid(), uv.hrtime())
  local err = M.write(new, 'wx', text) or M.fs('rename', new, file)
  if err then
    M.fs('unlink', new)
    error(err, 0)
  end
end

--- @param text string?
--- @return table? value nil if it is no JSON table.
function M.json(text)
  local ok, value = pcall(vim.json.decode, text or '', { luanil = { object = true, array = true } })
  return ok and type(value) == 'table' and value or nil
end

return M
