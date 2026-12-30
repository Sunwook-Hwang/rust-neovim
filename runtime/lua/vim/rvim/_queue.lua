-- What the user asked `vim.rvim.sessions` to send, and what became of it. No batch is sent twice, whatever happens to
-- the editors that send.
--
-- A project has a folder. In it "<batch>.json" has the text of a batch that was not sent yet, and "<batch>.<n>" is the
-- n-th attempt to send it: the first line says who tries, the second what came of it. Only one editor can create the
-- file of an attempt, and it does so before it sends. So an attempt without a second line may have arrived.
local io = require('vim.rvim._io')
local M = {}

--- @alias vim.rvim.sessions.BatchState
--- | 'new' Nobody asked for it, or it was dropped.
--- | 'queued' It was not sent.
--- | 'sending' An editor sends it now.
--- | 'unsure' The sending did not end: it may have arrived.
--- | 'sent'

--- How long an attempt can take. It is over if there is still no result then.
local longest = 60

--- The folder with the files of all projects. $NVIM_APPNAME does not count, as for the comments.
--- @return string
local function state_dir()
  local function absolute(name)
    local dir = vim.env[name]
    return dir and vim.fn.isabsolutepath(dir) == 1 and vim.fs.normalize(dir) or nil
  end
  local dir = absolute('XDG_STATE_HOME')
  if dir then
    return dir .. '/rvim/sessions'
  end
  local is_windows = vim.fn.has('win32') == 1
  dir = absolute(is_windows and 'LOCALAPPDATA' or 'HOME')
  if not dir then
    error('there is no state folder: $HOME is not set', 0)
  end
  return dir .. (is_windows and '/rvim-data/sessions' or '/.local/state/rvim/sessions')
end

--- The folder of a project.
--- @param root string
--- @return string
function M.dir(root)
  local name = vim.fn.strcharpart(vim.fs.basename(root):gsub('[^%w\128-\255]', '_'), 0, 40)
  return ('%s/%s-%s'):format(state_dir(), name, vim.fn.sha256(root):sub(1, 16))
end

--- @param dir string
local function make(dir)
  vim.fn.mkdir(dir, 'p', tonumber('700', 8))
end

--- @class (private) vim.rvim.sessions.Record
--- @field batch integer
--- @field state vim.rvim.sessions.BatchState
--- @field attempts integer
--- @field text? string

--- @async
--- @param dir string
--- @param batch integer
--- @param attempts integer The number of files.
--- @return vim.rvim.sessions.Record
local function read(dir, batch, attempts)
  local record = { batch = batch, attempts = attempts, state = 'new' } --- @type vim.rvim.sessions.Record
  if attempts > 0 then
    local first, result = (io.read(('%s/%d.%d'):format(dir, batch, attempts)) or ''):match('^([^\n]*)\n?([^\n]*)')
    local by = io.json(first) or {}
    if result == 'sent' then
      record.state = 'sent'
      return record
    elseif result ~= 'refused' and result ~= 'dropped' then
      local is_running = result == ''
        and type(by.time) == 'number'
        and type(by.pid) == 'number'
        and math.abs(os.time() - by.time) < longest
        and by.host == vim.uv.os_gethostname()
        and type(vim.api.nvim_get_proc(by.pid)) == 'table'
      record.state = is_running and 'sending' or 'unsure'
    end
  end
  local content = io.json(io.read(('%s/%d.json'):format(dir, batch)))
  if content then
    record.text = content.text
    record.state = record.state == 'new' and 'queued' or record.state
  end
  return record
end

--- The batches that did not arrive for sure, the oldest first.
--- @async
--- @param dir string
--- @param only integer? Only this one, whatever its state is.
--- @return vim.rvim.sessions.Record[]
function M.list(dir, only)
  local attempts = {} --- @type table<integer, integer>
  local waiting = {} --- @type table<integer, true>
  local err, scan = io.fs('scandir', dir)
  while not err and scan do
    local name = vim.uv.fs_scandir_next(scan)
    if not name then
      break
    end
    local batch, kind = name:match('^(%d+)%.(%w+)$')
    batch = tonumber(batch)
    if batch and (kind == 'json' or tonumber(kind)) then
      attempts[batch] = math.max(attempts[batch] or 0, tonumber(kind) or 0)
      waiting[batch] = waiting[batch] or kind == 'json' or nil
    end
  end
  if only then
    return { read(dir, only, attempts[only] or 0) }
  end
  local records = {} --- @type vim.rvim.sessions.Record[]
  io.each(vim.tbl_keys(waiting), function(batch)
    local record = read(dir, batch, attempts[batch])
    if record.state ~= 'sent' and record.state ~= 'new' then
      records[#records + 1] = record
    end
  end)
  table.sort(records, function(a, b)
    return a.batch < b.batch
  end)
  return records
end

--- Keeps the text of a batch until it was sent.
--- @async
--- @param dir string
--- @param batch integer
--- @param text string
function M.add(dir, batch, text)
  make(dir)
  io.replace(('%s/%d.json'):format(dir, batch), vim.json.encode({ text = text }))
end

--- Takes a batch for sending. False if somebody else did since `record` was read.
--- @async
--- @param dir string
--- @param record vim.rvim.sessions.Record
--- @param session string
--- @return boolean
function M.take(dir, record, session)
  local by = { pid = vim.uv.os_getpid(), host = vim.uv.os_gethostname(), time = os.time(), session = session }
  local file = ('%s/%d.%d'):format(dir, record.batch, record.attempts + 1)
  local err = io.write(file, 'wx', vim.json.encode(by) .. '\n')
  if err and err:find('^EEXIST') then
    return false
  elseif err then
    error(err, 0)
  end
  record.attempts = record.attempts + 1
  return true
end

--- Writes down what came of the attempt of `take`.
--- @async
--- @param dir string
--- @param record vim.rvim.sessions.Record
--- @param result 'sent'|'refused'|'dropped'|'unsure' "refused": nothing of it reached the session.
function M.close(dir, record, result)
  local text = ('%s/%d.json'):format(dir, record.batch)
  if result == 'dropped' then
    io.fs('unlink', text)
  end
  local err = io.write(('%s/%d.%d'):format(dir, record.batch, record.attempts), 'a', result .. '\n')
  if err then
    error(err, 0)
  elseif result == 'sent' then
    io.fs('unlink', text)
  end
end

--- Writes down what the user says about a batch that nobody sends now.
--- @async
--- @param dir string
--- @param record vim.rvim.sessions.Record
--- @param result 'sent'|'refused'|'dropped'
--- @return boolean done False if somebody else did something with it since `record` was read.
function M.settle(dir, record, result)
  if not M.take(dir, record, '') then
    return false
  end
  M.close(dir, record, result)
  return true
end

--- @async
--- @param dir string
--- @return table<string, any>? session The one that the user chose for the project.
function M.chosen(dir)
  return io.json(io.read(dir .. '/chosen.json'))
end

--- @async
--- @param dir string
--- @param session table<string, any>
function M.choose(dir, session)
  make(dir)
  io.replace(dir .. '/chosen.json', vim.json.encode(session))
end

return M
