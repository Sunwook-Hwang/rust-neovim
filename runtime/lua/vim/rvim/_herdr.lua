-- Sessions in the panes of herdr, through its command line. Written for herdr 0.9.
local io = require('vim.rvim._io')
local M = {}

--- @type table<string, vim.rvim.sessions.State>
local states = { working = 'working', blocked = 'approval', idle = 'waiting', done = 'waiting' }

--- The errors of `herdr agent prompt` after which nothing was typed into the pane.
local refusals = {
  agent_blocked = true,
  agent_not_found = true,
  agent_not_ready = true,
  agent_target_ambiguous = true,
  empty_agent_prompt = true,
  server_not_running = true,
}

--- @return boolean
function M.exists()
  return vim.fn.executable('herdr') == 1
end

--- Whether this editor runs in a pane.
--- @return boolean
function M.is_inside()
  return vim.env.HERDR_ENV == '1' and (vim.env.HERDR_PANE_ID or '') ~= '' and M.exists()
end

--- @async
--- @param command string[]
--- @param timeout integer?
--- @return table? result
--- @return string code Of the error, or "" if herdr did not give one.
--- @return string message
local function herdr(command, timeout)
  local done = io.run({ 'herdr', unpack(command) }, { timeout = timeout })
  local answer = io.json(done.code == 0 and done.stdout or done.stderr)
  if done.code == 0 then
    if answer and type(answer.result) == 'table' then
      return answer.result, '', ''
    end
    return nil, '', 'herdr gave an answer that is not known'
  end
  local err = answer and type(answer.error) == 'table' and answer.error or {}
  local message = err.message or vim.trim(done.stderr or '')
  return nil, done.code == 2 and 'usage' or err.code or '', message ~= '' and message or 'herdr ended with an error'
end

local known --- @type boolean?
local version = '?'

--- Whether this herdr takes a text as the one that this was written for does.
--- @async
--- @return string? problem
function M.problem()
  if known == nil then
    version = vim.trim(io.run({ 'herdr', '--version' }).stdout or ''):match('^herdr (%S+)$') or '?'
    if version:match('^0%.9%.') then
      known = true
    else
      local help = io.run({ 'herdr', 'agent', 'prompt', '--help' })
      known = help.code == 0 and (help.stdout .. help.stderr):find('herdr agent prompt <TARGET> <TEXT>', 1, true) ~= nil
    end
  end
  return not known and ('herdr %s is not known, nothing is sent through it'):format(version) or nil
end

--- @param agent table<string, any> As herdr describes it.
--- @return vim.rvim.Session?
local function session_of(agent)
  for _, field in ipairs({ 'agent', 'pane_id', 'terminal_id' }) do
    if type(agent[field]) ~= 'string' then
      return
    end
  end
  local own = type(agent.agent_session) == 'table' and agent.agent_session or {}
  return {
    tool = agent.agent,
    where = 'herdr',
    place = agent.terminal_id,
    pane = agent.pane_id,
    conversation = own.kind == 'id' and type(own.value) == 'string' and own.value or nil,
    cwd = agent.foreground_cwd or agent.cwd,
    title = agent.name or agent.terminal_title_stripped,
    state = states[agent.agent_status] or 'unknown',
    turn = agent.state_change_seq,
  }
end

--- @async
--- @return vim.rvim.Session[]
--- @return string? problem
function M.list()
  local result, code, message = herdr({ 'agent', 'list' })
  if code == 'server_not_running' then
    return {}
  elseif not result then
    return {}, message
  elseif type(result.agents) ~= 'table' then
    return {}, 'herdr gave an answer that is not known'
  end
  return vim.iter(result.agents):map(session_of):totable()
end

--- Finds out which process the session is. A pane can get another agent, and herdr knows the conversation only with its
--- integration.
--- @async
--- @param session vim.rvim.Session
function M.identify(session)
  local result = herdr({ 'pane', 'process-info', '--pane', session.pane })
  local info = result and result.process_info
  local processes = type(info) == 'table' and info.foreground_processes
  for _, process in ipairs(type(processes) == 'table' and processes or {}) do
    local names = {
      process.name or '',
      process.argv0 or '',
      process.argv and process.argv[1] or '',
      process.argv and process.argv[2] or '',
    }
    for _, name in ipairs(names) do
      if vim.fs.basename(name):gsub('%.%w+$', '') == session.tool then
        session.pid = math.min(session.pid or process.pid, process.pid)
      end
    end
  end
end

--- @async
--- @param session vim.rvim.Session
--- @param text string
--- @return 'sent'|'refused'|'unsure'
--- @return string? message
function M.send(session, text)
  local result, code, message = herdr({ 'agent', 'prompt', session.pane, text }, 30000)
  if result then
    return 'sent'
  end
  return (refusals[code] or code == 'usage') and 'refused' or 'unsure', message
end

--- Waits until the session is in another state than the one it was in, without asking again and again.
--- @param session vim.rvim.Session
--- @param callback fun(goes_on: boolean) It is time to look. Not called after `stop`.
--- @return fun() stop
function M.watch(session, callback)
  local command = { 'herdr', 'agent', 'wait', session.pane, '--timeout', '600000' }
  for state, ours in pairs(vim.tbl_extend('error', states, { unknown = 'unknown' })) do
    if ours ~= session.state then
      vim.list_extend(command, { '--until', state })
    end
  end
  local stopped = false
  local ok, job = pcall(vim.system, command, { stdout = false, stderr = false }, function()
    if not stopped then
      callback(false)
    end
  end)
  return function()
    stopped = true
    if ok and not job:is_closing() then
      job:kill('sigterm')
    end
  end
end

--- Starts a tool in a new pane beside this one, which keeps the focus.
--- @async
--- @param tool string
--- @param args string[]
--- @param cwd string
--- @return vim.rvim.Session
function M.start(tool, args, cwd)
  local direction = vim.o.columns >= 160 and 'right' or 'down'
  local result, _, message =
    herdr({ 'pane', 'split', '--current', '--direction', direction, '--cwd', cwd, '--no-focus' })
  local pane = result and type(result.pane) == 'table' and result.pane.pane_id
  if type(pane) ~= 'string' then
    error(result and 'herdr gave an answer that is not known' or message, 0)
  end
  local name = 'rvim-' .. pane:lower():gsub('[^%w]', '-'):sub(1, 27)
  local command = { 'agent', 'start', name, '--kind', tool, '--pane', pane }
  if #args > 0 then
    vim.list_extend(command, { '--', unpack(args) })
  end
  local code
  result, code, message = herdr(command, 40000)
  -- It runs if it is not ready: it asks whether to trust the folder, for example.
  if not result and code ~= 'agent_not_ready' and code ~= 'timeout' then
    error(message, 0)
  end
  for _, session in ipairs((M.list())) do
    if session.pane == pane then
      return session
    end
  end
  error(('%s does not run in the new pane %s'):format(tool, pane), 0)
end

return M
