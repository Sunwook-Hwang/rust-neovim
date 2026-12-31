-- Sessions in `:terminal` buffers of this editor.
local io = require('vim.rvim._io')
local api = vim.api
local M = {}

--- What Claude Code writes to a file at each step, one word a line. The hooks are for the sessions that rvim starts and
--- are given on the command line, so no settings file changes. The state that a word stands for:
--- @type table<string, vim.rvim.sessions.State>
local words = { start = 'waiting', working = 'working', approval = 'approval', waiting = 'waiting', ended = 'ended' }

--- { event, matcher, word }
local hooks = {
  { 'UserPromptSubmit', nil, 'working' },
  { 'PostToolUse', nil, 'working' },
  { 'PostToolUseFailure', nil, 'working' },
  { 'PreToolUse', 'AskUserQuestion|ExitPlanMode', 'approval' },
  { 'PermissionRequest', nil, 'approval' },
  { 'Notification', 'permission_prompt|elicitation_dialog|elicitation_url_dialog|agent_needs_input', 'approval' },
  { 'Notification', 'idle_prompt', 'waiting' },
  { 'Stop', nil, 'waiting' },
  { 'StopFailure', nil, 'waiting' },
  { 'Interrupt', nil, 'waiting' },
  { 'SessionEnd', 'logout|prompt_input_exit|other', 'ended' },
}

--- What rvim knows about a session that it started itself, by buffer.
--- @type table<integer, {tool: string, conversation?: string, events?: string}>
local started = {}

--- @param events string The file.
--- @return string settings For `claude --settings`.
local function settings(events)
  local to = (" >> '%s'"):format(events:gsub("'", "'\\''"))
  local all = vim.defaulttable()
  local function add(event, matcher, command)
    table.insert(all[event], { matcher = matcher, hooks = { { type = 'command', command = command .. to } } })
  end
  -- What it says about itself has the id of the conversation, which is another one after `/clear`.
  add('SessionStart', 'startup|resume|clear|fork', [[printf 'start %s\n' "$(tr -d '\n')"]])
  for _, hook in ipairs(hooks) do
    add(hook[1], hook[2], ([[printf '%s\n']]):format(hook[3]))
  end
  return vim.json.encode({ hooks = all })
end

--- @param buf integer
--- @return integer? channel nil if nothing runs in the buffer.
local function channel_of(buf)
  if not api.nvim_buf_is_valid(buf) or vim.bo[buf].buftype ~= 'terminal' then
    return
  end
  local channel = vim.bo[buf].channel
  return channel > 0 and vim.fn.jobwait({ channel }, 0)[1] == -1 and channel or nil
end

--- @param command string The command line of a process.
--- @param tools string[]
--- @return string? tool
local function tool_of(command, tools)
  local parts = vim.split(command, '%s+', { trimempty = true })
  local first = vim.fs.basename(parts[1] or ''):gsub('^%-', '')
  if vim.list_contains({ 'node', 'bun', 'sh', 'bash' }, first) or first:lower():find('^python[%d.]*$') then
    -- The program is what it runs: the first word that is no option.
    local at = 2
    while vim.startswith(parts[at] or '', '-') do
      at = at + 1
    end
    first = vim.fs.basename(parts[at] or ''):gsub('%.%w+$', '')
  end
  return vim.list_contains(tools, first) and first or nil
end

--- What runs in the foreground of a terminal: only that reads what is typed there.
--- @async
--- @param channel integer
--- @param tools string[]
--- @return {pid: integer, tool: string}?
local function foreground(channel, tools)
  local tty = (api.nvim_get_chan_info(channel).pty or ''):match('^/dev/(.+)$')
  if not tty then
    return
  end
  local done = io.run({ 'ps', '-ww', '-o', 'pid=,stat=,command=', '-t', tty })
  local found --- @type {pid: integer, tool: string}?
  for line in vim.gsplit(done.stdout or '', '\n') do
    local pid, stat, command = line:match('^%s*(%d+)%s+(%S+)%s+(.*)$')
    local tool = pid and stat:find('+', 1, true) and tool_of(command, tools)
    if tool and (not found or tonumber(pid) < found.pid) then
      found = { pid = assert(tonumber(pid)), tool = tool }
    end
  end
  return found
end

--- @async
--- @param session vim.rvim.Session
--- @param events string
local function follow(session, events)
  for line in vim.gsplit(io.read(events) or '', '\n') do
    local word, said = line:match('^(%l+) ?(.*)$')
    if words[word] then
      session.state = words[word]
      session.turn = session.turn + 1
      if word == 'start' then
        session.conversation = (io.json(said) or {}).session_id or session.conversation
      end
    end
  end
end

--- @async
--- @param buf integer
--- @param tools string[]
--- @return vim.rvim.Session?
local function session_of(buf, tools)
  local channel = channel_of(buf)
  if not channel then
    return
  end
  local own = started[buf]
  local cwd = vim.fs.normalize(api.nvim_buf_get_name(buf):match('^term://(.-)//%d+:') or vim.fn.getcwd())
  local process = foreground(channel, tools)
  if not process and own and vim.fn.has('win32') == 1 then
    process = { pid = vim.b[buf].terminal_job_pid, tool = own.tool }
  end
  if not process then
    return
  end
  local session = {
    tool = process.tool,
    where = 'terminal',
    place = ('%d-%d'):format(vim.uv.os_getpid(), buf),
    buf = buf,
    pid = process.pid,
    cwd = cwd,
    title = vim.b[buf].term_title,
    state = 'unknown',
    turn = 0,
  } --- @type vim.rvim.Session
  if own and own.tool == process.tool then
    session.conversation = own.conversation
    if own.events then
      follow(session, own.events)
    end
  end
  return session
end

--- @async
--- @param tools string[]
--- @return vim.rvim.Session[]
function M.list(tools)
  local sessions = {} --- @type vim.rvim.Session[]
  io.each(api.nvim_list_bufs(), function(buf)
    sessions[#sessions + 1] = session_of(buf, tools)
  end)
  return sessions
end

--- Types the text as a paste, and Enter. The filter of 'termpastefilter' would take out the tabs.
--- @async
--- @param session vim.rvim.Session
--- @param text string Without control characters: one could end the paste.
--- @return 'sent'|'refused'|'unsure'
--- @return string? message
function M.send(session, text)
  local channel = channel_of(session.buf)
  if not channel or not pcall(api.nvim_chan_send, channel, '\27[200~' .. text .. '\27[201~') then
    return 'refused', 'the program in the terminal ended'
  end
  -- An Enter that comes with the text can be taken for a part of it.
  io.sleep(150)
  if channel_of(session.buf) ~= channel or not pcall(api.nvim_chan_send, channel, '\r') then
    return 'unsure', 'the program in the terminal ended while it got the text'
  end
  return 'sent'
end

--- @param session vim.rvim.Session
--- @param callback fun(goes_on: boolean) It is time to look, also at the start. Not called after `stop`.
--- @return fun() stop
function M.watch(session, callback)
  local stopped = false
  local function look()
    if not stopped then
      callback(true)
    end
  end
  local closed = api.nvim_create_autocmd('TermClose', { buffer = session.buf, callback = vim.schedule_wrap(look) })
  local own = started[session.buf]
  local event = own and own.events and vim.uv.new_fs_event()
  if event then
    event:start(own.events, {}, vim.schedule_wrap(look))
  end
  -- What came after the last look and before this is not told by anything else.
  vim.schedule(look)
  return function()
    if not stopped then
      stopped = true
      pcall(api.nvim_del_autocmd, closed)
      if event then
        event:close()
      end
    end
  end
end

--- Starts a tool in a new window beside this one, which keeps the focus.
--- @async
--- @param tool string
--- @param args string[]
--- @param cwd string
--- @param conversation string?
--- @return vim.rvim.Session
function M.start(tool, args, cwd, conversation)
  local command = { tool, unpack(args) }
  local events --- @type string?
  if tool == 'claude' then
    events = vim.fn.tempname()
    local err = io.write(events, 'wx', '')
    if err then
      error(err, 0)
    end
    vim.list_extend(command, { '--settings', settings(events) })
  end
  local buf = api.nvim_create_buf(true, false)
  local window = api.nvim_open_win(buf, false, { split = vim.o.columns >= 160 and 'right' or 'below', win = 0 })
  local ok, err = pcall(api.nvim_buf_call, buf, function()
    vim.fn.jobstart(command, { term = true, cwd = cwd })
  end)
  if not ok then
    api.nvim_win_close(window, true)
    api.nvim_buf_delete(buf, { force = true })
    error(err, 0)
  end
  started[buf] = { tool = tool, conversation = conversation, events = events }
  api.nvim_create_autocmd('BufWipeout', {
    buffer = buf,
    callback = function()
      started[buf] = nil
    end,
  })
  -- The process has the name of the tool only after its start.
  for _ = 1, 20 do
    local session = session_of(buf, { tool })
    if session then
      return session
    end
    io.sleep(50)
  end
  error(('%s does not run in the new terminal'):format(tool), 0)
end

return M
