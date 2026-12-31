--- @brief Sessions of AI agents that run beside the editor, and the way to send them something. An agent runs in a pane
--- of herdr, in a |terminal| of this editor, or it is a Codex conversation anywhere.
---
--- Nothing is sent unless a function that sends is called, and a user interface is to call one only when the user asks
--- for it. What cannot be sent now waits in a queue on the disk. All work is done without blocking: a callback gets an
--- error, or nil and the result.

local api = vim.api
local io = require('vim.rvim._io')
local herdr = require('vim.rvim._herdr')
local queue = require('vim.rvim._queue')
local terminal = require('vim.rvim._terminal')
local M = {}

--- @alias vim.rvim.sessions.State
--- | 'working'
--- | 'waiting' It waits for input.
--- | 'approval' It asks the user something, for example whether it may run a command.
--- | 'ended'
--- | 'unknown'

--- @class vim.rvim.Session
--- @field tool string "claude", "codex", "agy", or another one that herdr knows.
--- @field where 'herdr'|'terminal'|'codex' "codex": a conversation that gets its messages from `codex queue`.
--- @field conversation? string Its id for the tool, if it is known.
--- @field cwd? string
--- @field state vim.rvim.sessions.State
--- @field title? string
--- @field buf? integer The buffer of the terminal.
--- @field pane? string The pane of herdr.
--- @field place? string What does not change while the terminal exists.
--- @field pid? integer
--- @field turn? integer Is another number after every change of the state.
--- @field package other? {conversation?: string, pid?: integer}

--- @class vim.rvim.sessions.Opts
--- @field buf? integer A buffer of the project.
--- @field path? string A file or folder of the project. Default: the current buffer, else the working directory.
--- @field root? string The root of the project if it is known, as from |vim.rvim.comments.project()|.

--- @class (private) vim.rvim.sessions.Project
--- @field root string
--- @field repository? string The Git folder that all its worktrees share.
--- @field dir string For the files of the queue.

--- How to start a tool, and how to go on with a conversation.
--- @type table<string, {new: (fun(id: string): string[])?, resume: fun(id: string): string[]}>
local tools = {
  claude = {
    new = function(id)
      return { '--session-id', id }
    end,
    resume = function(id)
      return { '--resume', id }
    end,
  },
  codex = {
    resume = function(id)
      return { 'resume', id }
    end,
  },
  agy = {
    resume = function(id)
      return { '--conversation', id }
    end,
  },
}
local tool_names = { 'claude', 'codex', 'agy' }

--- A command line cannot have more than this on every system, with what else is in it.
local longest = 24000

--- What is known in this editor about the session of a project, by root.
--- @class (private) vim.rvim.sessions.Known
--- @field session? vim.rvim.Session
--- @field chosen boolean Whether the user chose it.
--- @field queued integer
--- @field stop? fun() Ends what watches the session.
--- @field watched? vim.rvim.sessions.State The state from which on it is watched.
--- @field look? 'now'|'again'
--- @field pause integer In ms, before the next look.
--- @type table<string, vim.rvim.sessions.Known>
local current = {}
--- The project of a folder.
--- @type table<string, vim.rvim.sessions.Project>
local projects = {}
--- When something was sent to a session, and its `turn` then.
--- @type table<string, {time: integer, turn?: integer}>
local last_sent = {}

--- @async
--- @param path string
--- @return string
local function real(path)
  local _, found = io.fs('realpath', path)
  return found and vim.fs.normalize(found) or path
end

--- @async
--- @param dir string Without links.
--- @return string? root The Git working folder around it.
--- @return string? repository
local function git_of(dir)
  while true do
    local git = vim.fs.joinpath(dir, '.git')
    local _, stat = io.fs('lstat', git)
    if stat then
      local link = stat.type == 'file' and (io.read(git) or ''):match('^gitdir: ([^\r\n]+)')
      if link then
        git = vim.fs.normalize(vim.fs.abspath(vim.fn.isabsolutepath(link) == 1 and link or vim.fs.joinpath(dir, link)))
        local common = (io.read(vim.fs.joinpath(git, 'commondir')) or ''):match('^[^\r\n]+')
        if common then
          git = vim.fn.isabsolutepath(common) == 1 and common or vim.fs.joinpath(git, common)
        end
      end
      return dir, real(git)
    end
    local parent = vim.fs.dirname(dir)
    if parent == dir then
      return
    end
    dir = parent
  end
end

--- @param opts vim.rvim.sessions.Opts?
--- @return string dir
local function dir_of(opts)
  opts = opts or {}
  if opts.root then
    return vim.fs.normalize(opts.root)
  end
  if opts.path then
    local path = vim.fs.normalize(vim.fs.abspath(opts.path))
    return vim.fn.isdirectory(path) == 1 and path or vim.fs.dirname(path)
  end
  local buf = vim._resolve_bufnr(opts.buf)
  local name = api.nvim_buf_get_name(buf)
  if name == '' or vim.bo[buf].buftype ~= '' or name:match('^%a[%w+.-]+://') then
    return vim.fs.normalize(vim.fn.getcwd())
  end
  return vim.fs.dirname(vim.fs.normalize(name))
end

--- @async
--- @param opts vim.rvim.sessions.Opts?
--- @param dir string
--- @param cwd string
--- @return vim.rvim.sessions.Project
local function project_of(opts, dir, cwd)
  local here = real(dir)
  local root, repository = git_of(here)
  if opts and opts.root then
    root = here
  elseif not root then
    cwd = real(cwd)
    root = (vim.fs.relpath(cwd, here) and cwd) or here
  end
  --- @cast root string
  projects[dir] = { root = root, repository = repository, dir = queue.dir(root) }
  current[root] = current[root] or { queued = 0, chosen = false, pause = 0 }
  return projects[dir]
end

--- Starts `work` with the project that `opts` means.
--- @param opts vim.rvim.sessions.Opts?
--- @param callback fun(err: string?, ...: any)?
--- @param work async fun(project: vim.rvim.sessions.Project): ...: any
local function start(opts, callback, work)
  local dir, cwd = dir_of(opts), vim.fn.getcwd()
  io.start(function()
    return work(project_of(opts, dir, cwd))
  end, callback)
end

--- Whether both are the same conversation; nil if nothing tells, or if it is another one in the same process: the user
--- cleared it, for example.
--- @param a vim.rvim.Session
--- @param b vim.rvim.Session
--- @return boolean?
local function is_same(a, b)
  local is_process --- @type boolean?
  if a.pid and b.pid then
    is_process = a.pid == b.pid
  end
  if a.where ~= b.where or a.tool ~= b.tool or a.place ~= b.place then
    return false
  elseif a.conversation and b.conversation then
    if a.conversation == b.conversation then
      return true
    elseif is_process then
      return nil
    end
    return false
  end
  return is_process
end

--- `now` if it may be the session that it was `before`; nil if it is another one. If nothing tells, it is one of which
--- the state is not known, and `other` has what is different until the user says that it is the right one.
--- @param before vim.rvim.Session
--- @param now vim.rvim.Session
--- @return vim.rvim.Session?
local function renewed(before, now)
  local same = is_same(before, now)
  if same then
    return vim.tbl_extend('keep', now, { conversation = before.conversation })
  elseif same == nil then
    local session = vim.deepcopy(now)
    session.state = now.state == 'waiting' and 'unknown' or now.state
    session.conversation, session.pid = before.conversation, before.pid
    session.other = { conversation = now.conversation, pid = now.pid }
    return session
  end
end

--- The name of a session in the files.
--- @param session vim.rvim.Session
--- @return string
local function id_of(session)
  return ('%s:%s'):format(session.tool, session.conversation or ('%s:%s'):format(session.place, session.pid or '?'))
end

--- @param session vim.rvim.Session
--- @return string
local function label_of(session)
  local title = (session.title or ''):gsub('%c', '')
  title = title ~= '' and (' "%s"'):format(title) or ''
  local where = session.pane and 'herdr ' .. session.pane
    or session.buf and ('terminal %d'):format(session.buf)
    or session.where
  return ('%s%s (%s)'):format(session.tool, title, where)
end

--- What is stored of a session.
--- @param session vim.rvim.Session
--- @return table<string, any>
local function stored(session)
  local fields = {} --- @type table<string, any>
  for _, name in ipairs({ 'tool', 'where', 'place', 'pane', 'conversation', 'pid', 'cwd' }) do
    fields[name] = session[name]
  end
  return fields
end

--- Every session that runs now.
--- @async
--- @return vim.rvim.Session[] sessions
--- @return string[] problems
local function running()
  local sessions, problems = {}, {} --- @type vim.rvim.Session[], string[]
  io.each({
    function()
      vim.list_extend(sessions, terminal.list(tool_names))
    end,
    function()
      if herdr.exists() then
        local found, problem = herdr.list()
        vim.list_extend(sessions, found)
        problems[1] = problem
      end
    end,
  }, function(look)
    look()
  end)
  return sessions, problems
end

--- The session as it is now: `state` is "ended" if it is not there any more.
--- @async
--- @param session vim.rvim.Session
--- @return vim.rvim.Session
local function look_at(session)
  if session.where == 'codex' then
    return session
  end
  local found --- @type vim.rvim.Session[]
  if session.where == 'herdr' then
    local problem
    found, problem = herdr.list()
    if problem then
      return vim.tbl_extend('force', session, { state = 'unknown' })
    end
  else
    found = terminal.list(tool_names)
  end
  for _, now in ipairs(found) do
    if now.place == session.place then
      if now.where == 'herdr' then
        herdr.identify(now)
      end
      return renewed(session, now) or vim.tbl_extend('force', session, { state = 'ended' })
    end
  end
  return vim.tbl_extend('force', session, { state = 'ended' })
end

--- @param project vim.rvim.sessions.Project
local function changed(project)
  local known = current[project.root]
  api.nvim_exec_autocmds('User', {
    pattern = 'RvimSession',
    modeline = false,
    data = { root = project.root, session = vim.deepcopy(known.session), queued = known.queued },
  })
  vim.cmd.redrawstatus({ bang = true })
end

--- herdr tells the user itself what its agents need.
--- @param before vim.rvim.sessions.State
--- @param session vim.rvim.Session
--- @param queued integer
local function tell(before, session, queued)
  if session.where ~= 'terminal' or before ~= 'working' or vim.fn.bufwinid(session.buf) ~= -1 then
    return
  end
  local what = ({ approval = 'asks for approval', waiting = 'waits for input', ended = 'ended' })[session.state]
  if what then
    local waiting = queued > 0 and (', batches in the queue: %d'):format(queued) or ''
    vim.notify(('%s %s%s'):format(session.tool, what, waiting))
  end
end

local watch --- @type fun(project: vim.rvim.sessions.Project)

--- @param project vim.rvim.sessions.Project
--- @param session vim.rvim.Session
local function set_session(project, session)
  local known = current[project.root]
  local before = known.session
  local is_other = not before or is_same(before, session) == false
  -- Two looks can overlap: the state that the older one saw does not come back. The rest can be what the user decided.
  local is_old = not is_other and session.where == 'terminal' and (session.turn or 0) < (before.turn or 0)
  if is_old then
    session = vim.tbl_extend('force', session, { state = before.state, turn = before.turn })
  end
  known.session = session
  if is_other or before.state ~= session.state then
    changed(project)
  end
  if not is_other and before.state ~= session.state then
    tell(before.state, session, known.queued)
  end
  -- A new watch begins with a look.
  if known.stop and (is_other or is_old or known.watched ~= session.state) then
    known.stop()
    known.stop = nil
  end
  if not known.stop and session.where ~= 'codex' and session.state ~= 'ended' then
    watch(project)
  end
end

--- @param project vim.rvim.sessions.Project
local function look_again(project)
  local known = current[project.root]
  if known.look then
    known.look = 'again'
    return
  end
  known.look = 'now'
  io.start(function()
    local session = known.session --[[@as vim.rvim.Session]]
    return session, look_at(session)
  end, function(err, session, now)
    -- What was seen of a session that was stored anew meanwhile is not used.
    local is_late = known.look == 'again' or known.session ~= session
    known.look = nil
    if not err and known.session == session then
      set_session(project, now)
    end
    if is_late then
      look_again(project)
    end
  end)
end

--- Keeps the state of the session of a project up to date.
function watch(project)
  local known = current[project.root]
  local session = known.session --[[@as vim.rvim.Session]]
  local began = vim.uv.hrtime()
  known.watched = session.state
  known.stop = (session.where == 'herdr' and herdr or terminal).watch(session, function(goes_on)
    if goes_on then
      return look_again(project)
    end
    known.stop = nil
    -- A herdr that cannot wait answers at once. It is asked more and more seldom.
    local is_quick = vim.uv.hrtime() - began < 1e9
    known.pause = is_quick and math.min(known.pause * 2 + 250, 60000) or 0
    vim.defer_fn(function()
      look_again(project)
    end, known.pause)
  end)
end

api.nvim_create_autocmd('VimLeavePre', {
  group = api.nvim_create_augroup('rvim.sessions', {}),
  desc = 'End the programs that wait for a session',
  callback = function()
    for _, known in pairs(current) do
      if known.stop then
        known.stop()
      end
    end
  end,
})

--- @async
--- @param project vim.rvim.sessions.Project
local function count(project)
  local known = current[project.root]
  local queued = #queue.list(project.dir)
  if queued ~= known.queued then
    known.queued = queued
    changed(project)
  end
end

--- @class vim.rvim.sessions.Found
--- @field root string The root of the project.
--- @field sessions vim.rvim.Session[] Those that run in the repository of the project, in a worktree of it, or in its
---   folder if it has no Git. Those in the project itself are first.
--- @field session? vim.rvim.Session The one to use: the one that the user chose, or the only one if none was chosen.
--- @field gone? vim.rvim.Session The one that the user chose, if it does not run any more.
--- @field problems string[] What kept sessions from being found.

--- @async
--- @param project vim.rvim.sessions.Project
--- @return vim.rvim.sessions.Found
local function find(project)
  local known = current[project.root]
  local all, problems = running()
  local sessions, near = {}, {} --- @type vim.rvim.Session[], table<vim.rvim.Session, boolean>
  io.each(all, function(session)
    if type(session.cwd) ~= 'string' then
      return
    end
    local cwd = real(session.cwd)
    local root, repository = git_of(cwd)
    near[session] = root == project.root or vim.fs.relpath(project.root, cwd) ~= nil
    if (project.repository and repository == project.repository) or (not repository and near[session]) then
      sessions[#sessions + 1] = session
      if session.where == 'herdr' then
        herdr.identify(session)
      end
    end
  end)
  table.sort(sessions, function(a, b)
    if near[a] ~= near[b] then
      return near[a]
    end
    return id_of(a) < id_of(b)
  end)

  local result = { root = project.root, sessions = sessions, problems = problems } --- @type vim.rvim.sessions.Found
  local chosen = known.chosen and known.session or queue.chosen(project.dir) --[[@as vim.rvim.Session?]]
  if chosen and chosen.where == 'codex' then
    result.session = vim.tbl_extend('force', chosen, { state = 'unknown' })
  elseif chosen then
    for i, session in ipairs(sessions) do
      local same = renewed(chosen, session)
      if same then
        sessions[i], result.session = same, same
      end
    end
    if not result.session then
      result.gone = vim.tbl_extend('force', chosen, { state = 'ended' })
    end
  elseif #sessions == 1 then
    result.session = sessions[1]
  end
  return result
end

--- @async
--- @param project vim.rvim.sessions.Project
--- @param session vim.rvim.Session
local function choose(project, session)
  queue.choose(project.dir, stored(session))
  current[project.root].chosen = true
  set_session(project, session)
end

--- Takes out what a terminal would act on. Tabs and line breaks stay.
--- @param text string
--- @return string
local function clean(text)
  text = text:gsub('\r\n', '\n'):gsub('[%z\1-\8\11-\31\127]', '')
  -- The controls U+0080 to U+009F, and bytes that are no UTF-8: a terminal may read them as such controls.
  return (
    text:gsub('[\128-\255]+', function(bytes)
      local kept = {} --- @type string[]
      local at = 1
      while at <= #bytes do
        local char = bytes:match('^[\194-\223][\128-\191]', at)
          or bytes:match('^[\224-\239][\128-\191][\128-\191]', at)
          or bytes:match('^[\240-\244][\128-\191][\128-\191][\128-\191]', at)
        if not char then
          kept[#kept + 1] = '\239\191\189'
        elseif not char:find('^\194[\128-\159]') then
          kept[#kept + 1] = char
        end
        at = at + #(char or ' ')
      end
      return table.concat(kept)
    end)
  )
end

--- What is sent in the place of texts that are too long. The agent may be in another worktree, or in a subfolder.
--- @param project vim.rvim.sessions.Project
--- @param batches integer[]
--- @return string
local function notice(project, batches)
  local lines = {
    ('These are the code review comments of batch %s. Repository: %s'):format(table.concat(batches, ', '), project.root),
    'They are too long to send here. Read them with this command:',
  }
  for _, batch in ipairs(batches) do
    local root = project.root:gsub("'", "'\\''")
    lines[#lines + 1] = ("cd '%s' && rvim --comments --batch %d"):format(root, batch)
  end
  return table.concat(lines, '\n')
end

--- @async
--- @param prompt string
--- @param answers string[]
--- @return integer? answer
local function ask(prompt, answers)
  return io.wait(function(done)
    vim.ui.select(answers, { prompt = prompt, kind = 'rvim.sessions' }, function(_, i)
      done(i)
    end)
  end)
end

--- @class vim.rvim.sessions.Sent
--- @field status 'sent'|'queued'|'unsure' "unsure": it may have arrived, and is not sent again before the user says so.
--- @field reason? 'none'|'working'|'approval'|'ended'|'unknown'|'refused'|'busy' Why it was not sent. "none": no session is
---   chosen. "ended": this session does not run any more, perhaps another one is in its place. "refused": `message` says
---   why. "busy": another editor sends the batch now.
--- @field message? string What the program said with which it was to be sent.
--- @field session? vim.rvim.Session

--- Why nothing can be sent to a session now; nil if it can.
--- @param session vim.rvim.Session
--- @param is_asked boolean? The user wants to send although the state is not known.
--- @return string? reason
local function obstacle(session, is_asked)
  if session.where == 'codex' or (session.state == 'unknown' and is_asked) then
    return
  elseif session.state ~= 'waiting' then
    return session.state
  end
  -- The state that is known can be older than what was sent last.
  local last = last_sent[id_of(session)]
  if last and last.turn == session.turn and vim.uv.hrtime() - last.time < 5e9 then
    return 'working'
  end
end

--- @async
--- @param session vim.rvim.Session
--- @param text string
--- @return 'sent'|'refused'|'unsure'
--- @return string? message
local function transmit(session, text)
  if session.where == 'herdr' then
    return herdr.send(session, text)
  elseif session.where == 'terminal' then
    return terminal.send(session, text)
  end
  local done = io.run(
    { 'codex', 'queue', '--thread', session.conversation, '--message', text },
    { timeout = 30000, cwd = session.cwd }
  )
  if done.code == 0 then
    return 'sent'
  end
  -- 2: it did not understand the command. 127: it is not there.
  return (done.code == 2 or done.code == 127) and 'refused' or 'unsure', vim.trim(done.stderr or '')
end

local is_sending = false

--- @async
--- @param project vim.rvim.sessions.Project
--- @param records vim.rvim.sessions.Record[] Of batches that are in the queue.
--- @param session vim.rvim.Session
--- @param is_asked boolean?
--- @return vim.rvim.sessions.Sent
local function deliver(project, records, session, is_asked)
  local function queued(reason, message)
    return { status = 'queued', reason = reason, message = message, session = session }
  end
  local problem = session.where == 'herdr' and herdr.problem()
  if problem then
    return queued('refused', problem)
  end
  session = look_at(session)
  local reason = obstacle(session, is_asked)
  if reason then
    return queued(reason)
  end

  local taken, texts, batches = {}, {}, {} --- @type vim.rvim.sessions.Record[], string[], integer[]
  local function close(result)
    io.each(taken, function(record)
      queue.close(project.dir, record, result)
    end)
  end
  local now --- @type vim.rvim.Session
  local err = io.try(function()
    for _, record in ipairs(records) do
      if queue.take(project.dir, record, id_of(session)) then
        taken[#taken + 1], texts[#texts + 1], batches[#batches + 1] = record, record.text, record.batch
      end
    end
    -- Nothing comes between this look and the sending.
    now = #taken > 0 and look_at(session) or session
  end)
  reason = not err and (#taken == 0 and 'busy' or obstacle(now, is_asked)) or nil
  if err or reason then
    close('refused')
    if err then
      error(err, 0)
    end
    session = now
    return queued(reason)
  end

  local text = table.concat(texts, '\n\n')
  text = #text > longest and clean(notice(project, batches)) or text
  last_sent[id_of(now)] = { time = vim.uv.hrtime(), turn = now.turn }
  local result, message = transmit(now, text)
  close(result)
  if result == 'refused' then
    last_sent[id_of(now)] = nil
    return queued('refused', message)
  end
  return { status = result, message = message, session = now }
end

--- `deliver`, one at a time: what was sent decides whether more can be sent.
--- @async
--- @param project vim.rvim.sessions.Project
--- @param records vim.rvim.sessions.Record[]
--- @param session vim.rvim.Session
--- @param is_asked boolean?
--- @return vim.rvim.sessions.Sent
local function deliver_in_turn(project, records, session, is_asked)
  while is_sending do
    io.sleep(20)
  end
  is_sending = true
  local err, sent = io.try(function()
    return deliver(project, records, session, is_asked)
  end)
  is_sending = false
  if err then
    error(err, 0)
  end
  return sent
end

--- Sends to the session of the project. Asks the user if its state is not known.
--- @async
--- @param project vim.rvim.sessions.Project
--- @param records vim.rvim.sessions.Record[]
--- @return vim.rvim.sessions.Sent
local function deliver_to_session(project, records)
  local found = find(project)
  local session = found.session or found.gone
  local sent = { status = 'queued', reason = 'none' } --- @type vim.rvim.sessions.Sent
  if session then
    sent = deliver_in_turn(project, records, session)
    if sent.reason == 'unknown' then
      local what = sent.session.other and 'this may be another conversation' or 'its state is not known'
      local prompt = ('%s: %s. Send now?'):format(label_of(sent.session), what)
      if ask(prompt, { 'Send', 'Keep in the queue' }) == 1 then
        sent = deliver_in_turn(project, records, session, true)
      end
    end
    if sent.status == 'sent' then
      for name, value in pairs(sent.session.other or {}) do
        sent.session[name] = value
      end
      sent.session.other = nil
      choose(project, sent.session)
    else
      set_session(project, sent.session)
    end
  end
  count(project)
  return sent
end

--- @param n any
--- @return boolean
local function is_batch(n)
  return type(n) == 'number' and n > 0 and n % 1 == 0
end

--- @param session vim.rvim.Session
local function check_session(session)
  vim.validate('session', session, 'table')
  vim.validate('session.tool', session.tool, 'string')
  if session.where == 'codex' then
    vim.validate('session.conversation', session.conversation, 'string')
  elseif session.where ~= 'herdr' and session.where ~= 'terminal' then
    error('a session is in "herdr", in a "terminal" or in "codex"', 0)
  end
end

--- Looks for the sessions that belong to a project.
---
--- @param opts vim.rvim.sessions.Opts?
--- @param callback fun(err: string?, found: vim.rvim.sessions.Found?)
function M.find(opts, callback)
  start(opts, callback, function(project)
    local found = find(project)
    if found.session or found.gone then
      set_session(project, (found.session or found.gone) --[[@as vim.rvim.Session]])
    end
    count(project)
    return found
  end)
end

--- Uses a session for a project from now on, also in the next editor. A Codex conversation that is not in the list can
--- be given as { tool = "codex", where = "codex", conversation = id }.
---
--- @param session vim.rvim.Session
--- @param opts vim.rvim.sessions.Opts?
--- @param callback fun(err: string?)?
function M.choose(session, opts, callback)
  check_session(session)
  start(opts, callback, function(project)
    choose(project, vim.tbl_extend('keep', session, { state = 'unknown' }))
  end)
end

--- @async
--- @param project vim.rvim.sessions.Project
--- @param tool string
--- @param conversation string? With which to go on.
--- @param cwd string
--- @return vim.rvim.Session
local function run_tool(project, tool, conversation, cwd)
  local how = tools[tool]
  if not how then
    error(('rvim does not know how to start "%s"'):format(tool), 0)
  elseif vim.fn.executable(tool) == 0 then
    error(('%s is not installed'):format(tool), 0)
  end
  local args = {} --- @type string[]
  if conversation then
    args = how.resume(conversation)
  elseif how.new then
    local hex = vim.text.hexencode(assert(vim.uv.random(16))):lower()
    conversation = ('%s-%s-4%s-8%s-%s'):format(
      hex:sub(1, 8),
      hex:sub(9, 12),
      hex:sub(14, 16),
      hex:sub(18, 20),
      hex:sub(21)
    )
    args = how.new(conversation)
  end
  local session --- @type vim.rvim.Session
  if herdr.is_inside() and not herdr.problem() then
    session = herdr.start(tool, args, cwd)
    herdr.identify(session)
  else
    session = terminal.start(tool, args, cwd, conversation)
  end
  session.conversation = session.conversation or conversation
  choose(project, session)
  return session
end

--- Starts a session in the root of the project and chooses it: in a pane of herdr if the editor is in one, else in a
--- terminal of the editor.
---
--- @param tool 'claude'|'codex'|'agy'
--- @param opts vim.rvim.sessions.Opts?
--- @param callback fun(err: string?, session: vim.rvim.Session?)?
function M.start(tool, opts, callback)
  start(opts, callback, function(project)
    return run_tool(project, tool, nil, project.root)
  end)
end

--- Goes on with the conversation of a session that ended, in a new pane or terminal as |vim.rvim.sessions.start()|, and
--- chooses it.
---
--- @param session vim.rvim.Session
--- @param opts vim.rvim.sessions.Opts?
--- @param callback fun(err: string?, session: vim.rvim.Session?)?
function M.resume(session, opts, callback)
  check_session(session)
  start(opts, callback, function(project)
    if not session.conversation then
      error(('it is not known which conversation of %s that was'):format(session.tool), 0)
    end
    local cwd = session.cwd
    return run_tool(
      project,
      session.tool,
      session.conversation,
      cwd and vim.fn.isdirectory(cwd) == 1 and cwd or project.root
    )
  end)
end

--- Gives the session to use. If the user has to decide, asks with |vim.ui.select()|: which one, or whether to go on with
--- the one that ended, or to start a new one.
---
--- @param opts (vim.rvim.sessions.Opts | {again?: boolean})? `again`: ask also if a session is chosen.
--- @param callback fun(err: string?, session: vim.rvim.Session?) No session if the user did not choose one.
function M.select(opts, callback)
  start(opts, callback, function(project)
    local found = find(project)
    count(project)
    if found.session and not (opts and opts.again) then
      set_session(project, found.session)
      return found.session
    end
    local labels, actions = {}, {} --- @type string[], (async fun(): vim.rvim.Session)[]
    for _, session in ipairs(found.sessions) do
      labels[#labels + 1] = ('%s [%s] %s'):format(
        label_of(session),
        session.state,
        vim.fn.fnamemodify(session.cwd, ':~')
      )
      actions[#actions + 1] = function()
        choose(project, session)
        return session
      end
    end
    local gone = found.gone
    if gone and gone.conversation and tools[gone.tool] and vim.fn.executable(gone.tool) == 1 then
      labels[#labels + 1] = ('Go on with the %s session that ended'):format(gone.tool)
      actions[#actions + 1] = function()
        return run_tool(project, gone.tool, gone.conversation, gone.cwd or project.root)
      end
    end
    for _, tool in ipairs(tool_names) do
      if vim.fn.executable(tool) == 1 then
        labels[#labels + 1] = 'Start ' .. tool
        actions[#actions + 1] = function()
          return run_tool(project, tool, nil, project.root)
        end
      end
    end
    if #labels == 0 then
      error('no session runs in this repository, and neither claude, codex nor agy is installed', 0)
    end
    local answer = ask('Session', labels)
    return answer and actions[answer]() or nil
  end)
end

--- Sends a batch to the session that is chosen, or to the only one. Call this only when the user asked for it.
---
--- If the session works or waits for an approval, the batch waits in the queue until |vim.rvim.sessions.flush()|. If
--- the state is not known, the user is asked. A batch that was sent is not sent again, also not by another editor. If
--- it is not known whether it arrived, because an editor ended while it sent, the user is asked as well.
---
--- Control characters are taken out, but no tabs and line breaks. In the place of a text that is too long for a command
--- line the session gets the command with which it can read the comments of the batch.
---
--- @param batch integer The number from |vim.rvim.comments.sent()|.
--- @param text string
--- @param opts vim.rvim.sessions.Opts?
--- @param callback fun(err: string?, sent: vim.rvim.sessions.Sent?)?
function M.send(batch, text, opts, callback)
  vim.validate('batch', batch, is_batch, 'the number of a batch')
  vim.validate('text', text, 'string')
  text = clean(text)
  if text:find('^%s*[/!]') or not text:find('%S') then
    error('the text is empty, or an agent would take it for a command', 0)
  end
  start(opts, callback, function(project)
    local record = queue.list(project.dir, batch)[1]
    if record.state == 'sending' then
      return { status = 'queued', reason = 'busy' }
    elseif record.state == 'sent' then
      return { status = 'sent' }
    elseif record.state == 'unsure' then
      local prompt = ('Batch %d may have arrived already'):format(batch)
      local answer = ask(prompt, { 'Send it again', 'It arrived', 'Decide later' })
      if answer ~= 1 and answer ~= 2 then
        return { status = 'unsure' }
      elseif not queue.settle(project.dir, record, answer == 1 and 'refused' or 'sent') then
        return { status = 'queued', reason = 'busy' }
      elseif answer == 2 then
        count(project)
        return { status = 'sent' }
      end
    end
    record.text = text
    queue.add(project.dir, batch, text)
    return deliver_to_session(project, { record })
  end)
end

--- Sends all batches of the queue at once, as |vim.rvim.sessions.send()|, but not those that may have arrived. Call
--- this only when the user asked for it.
---
--- @param opts vim.rvim.sessions.Opts?
--- @param callback fun(err: string?, sent: vim.rvim.sessions.Sent?)? Without `sent` there was nothing to send.
function M.flush(opts, callback)
  start(opts, callback, function(project)
    local records = vim.tbl_filter(function(record)
      return record.state == 'queued' and type(record.text) == 'string'
    end, queue.list(project.dir))
    return #records > 0 and deliver_to_session(project, records) or nil
  end)
end

--- @class vim.rvim.sessions.Waiting
--- @field batch integer
--- @field state 'queued'|'sending'|'unsure' "unsure": it may have arrived.
--- @field text string

--- Gives the batches that were not sent for sure, the oldest first.
---
--- @param opts vim.rvim.sessions.Opts?
--- @param callback fun(err: string?, queue: vim.rvim.sessions.Waiting[]?)
function M.queue(opts, callback)
  start(opts, callback, function(project)
    count(project)
    return vim.tbl_map(function(record)
      return { batch = record.batch, state = record.state, text = record.text }
    end, queue.list(project.dir))
  end)
end

--- Takes a batch out of the queue.
---
--- @param batch integer
--- @param is_sent boolean Whether it arrived. It is never sent again then. Otherwise it was dropped, and can be sent.
--- @param opts vim.rvim.sessions.Opts?
--- @param callback fun(err: string?)?
function M.remove(batch, is_sent, opts, callback)
  vim.validate('batch', batch, is_batch, 'the number of a batch')
  start(opts, callback, function(project)
    local record = queue.list(project.dir, batch)[1]
    if record.state ~= 'queued' and record.state ~= 'unsure' then
      error(('batch %d is not in the queue'):format(batch), 0)
    elseif not queue.settle(project.dir, record, is_sent and 'sent' or 'dropped') then
      error(('batch %d is sent now'):format(batch), 0)
    end
    count(project)
  end)
end

--- What is known about the session of a project, for a status line: does no work. It is kept up to date after one of
--- the other functions found or started a session; with every change the |User| event "RvimSession" comes, with the
--- same table and the `root` of the project as its data.
---
--- @param opts vim.rvim.sessions.Opts?
--- @return {session?: vim.rvim.Session, queued: integer}? status nil if nothing asked for the sessions of the project.
function M.status(opts)
  local project = projects[dir_of(opts)]
  local known = project and current[project.root]
  return known and { session = vim.deepcopy(known.session), queued = known.queued } or nil
end

return M
