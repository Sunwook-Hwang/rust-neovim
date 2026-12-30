--- @brief Comments on the code of a project. They never change the text of a buffer or a file: they are in a file of
--- their own in the state folder, which `rvim --comments` reads and answers in without a running editor.
---
--- This module keeps them and follows their code. It shows nothing and sends nothing.

local api = vim.api
local work = require('vim.rvim._work')
local M = {}

--- @class vim.rvim.Comment
--- @field id integer The comment is called "c<id>".
--- @field file string From the root of the project on.
--- @field first integer First line of the code, counted from 1. The last one that is known if `found` is false.
--- @field last integer Last line of the code.
--- @field found? boolean Whether the code was found: false if the position is lost, nil if nobody looked for it.
--- @field state 'draft'|'sent'|'changed'|'answered'|'resolved' "changed": it was sent, and the code is another one.
--- @field changed boolean Whether the code is another one than when the comment was sent.
--- @field text string
--- @field code string The code that the comment is about, each line with its end.
--- @field current string The code when it was seen the last time.
--- @field session? string
--- @field batch? integer The number of the batch with which it was sent.
--- @field created integer Seconds since 1970.
--- @field replies {by: string, text: string, time: integer}[] `by` is "user" or "agent".

--- @class vim.rvim.comments.Opts
--- @field buf? integer A buffer of the project.
--- @field path? string A file or folder of the project. Default: the current buffer, else the working directory.

--- Two marks for the start and two for the end of the code. They have a different gravity: which one is right depends
--- on the change, and after it the text tells.
--- @class (private) vim.rvim.comments.Place
--- @field marks integer[]
--- @field code string

--- @class (private) vim.rvim.comments.Buffer
--- @field name string
--- @field places table<integer, vim.rvim.comments.Place>
--- @field lost table<integer, integer> The 'changedtick' for which the code of a comment is not in the buffer.

local ns = api.nvim_create_namespace('rvim.comments')
local buffers = {} --- @type table<integer, vim.rvim.comments.Buffer>
local context = 3
local save --- @type fun(buf: integer)

--- @param buf integer
--- @param first integer
--- @param last integer
--- @return string
local function text_of(buf, first, last)
  local lines = api.nvim_buf_get_lines(buf, math.max(first, 1) - 1, math.max(last, 0), false)
  for i, line in ipairs(lines) do
    lines[i] = line:gsub('\r$', '') .. '\n'
  end
  return table.concat(lines)
end

--- @param buf integer
--- @param first integer
--- @param last integer
local function anchor_of(buf, first, last)
  return {
    first = first,
    last = last,
    code = text_of(buf, first, last),
    before = text_of(buf, first - context, first - 1),
    after = text_of(buf, last + 1, last + context),
  }
end

local function watch()
  local group = api.nvim_create_augroup('rvim.comments', {})
  api.nvim_create_autocmd({ 'BufWritePost', 'BufUnload' }, {
    group = group,
    desc = 'Remember where the code of the comments is',
    callback = function(args)
      save(args.buf)
    end,
  })
  api.nvim_create_autocmd('VimLeavePre', {
    group = group,
    desc = 'Remember where the code of the comments is',
    callback = function()
      vim.iter(vim.tbl_keys(buffers)):each(save)
    end,
  })
end

--- @param buf integer
--- @return vim.rvim.comments.Buffer
local function buffer_of(buf)
  local name = work.file_of(buf)
  if not name then
    error('the buffer has no file', 0)
  end
  if next(buffers) == nil then
    watch()
  end
  local known = buffers[buf]
  if known and known.name == name then
    return known
  end
  if not known then
    api.nvim_buf_attach(buf, false, {
      -- All lines are new ones: no mark says anything.
      on_reload = function()
        api.nvim_buf_clear_namespace(buf, ns, 0, -1)
        buffers[buf].places, buffers[buf].lost = {}, {}
      end,
      on_detach = function()
        buffers[buf] = nil
      end,
    })
  end
  api.nvim_buf_clear_namespace(buf, ns, 0, -1)
  buffers[buf] = { name = name, places = {}, lost = {} }
  return buffers[buf]
end

--- @param buf integer
--- @param known vim.rvim.comments.Buffer
--- @param id integer
--- @param first integer
--- @param last integer
local function set_marks(buf, known, id, first, last)
  local old = known.places[id]
  local marks = {} --- @type integer[]
  for i, row in ipairs({ first - 1, first - 1, last, last }) do
    marks[i] = api.nvim_buf_set_extmark(buf, ns, row, 0, {
      id = old and old.marks[i],
      right_gravity = i % 2 == 1,
      strict = false,
    })
  end
  known.places[id] = { marks = marks, code = text_of(buf, first, last) }
end

--- @param text string
--- @return integer
local function lines_in(text)
  return select(2, text:gsub('\n', ''))
end

--- Where the marks say that the code of the comment is; nil if they cannot tell.
--- @param buf integer
--- @param known vim.rvim.comments.Buffer
--- @param comment vim.rvim.Comment
--- @return integer? first
--- @return integer? last
local function marked(buf, known, comment)
  local place = known.places[comment.id]
  if not place then
    return
  end
  local count = api.nvim_buf_line_count(buf)
  local rows = {} --- @type integer[]
  for i, mark in ipairs(place.marks) do
    local at = api.nvim_buf_get_extmark_by_id(buf, ns, mark, {})
    if not at[1] then
      return
    end
    -- The line of an end mark that is not at its start belongs to the code: lines were joined.
    rows[i] = math.min(at[1] + ((i > 2 and at[2] > 0) and 1 or 0), count)
  end
  local start_right, start_left, end_right, end_left = unpack(rows)
  for _, at in ipairs({
    { start_right, end_left },
    { start_left, end_right },
    { start_left, end_left },
    { start_right, end_right },
  }) do
    if at[1] < at[2] and text_of(buf, at[1] + 1, at[2]) == place.code then
      return at[1] + 1, at[2]
    end
  end
  local is_all = start_left == 0 and end_right == count
  if start_left < end_right and not (is_all and count > lines_in(place.code) + context) then
    -- When a change was undone, the code that was commented on is there again, and maybe less than all of this.
    local text, code = '\n' .. text_of(buf, start_left + 1, end_right), '\n' .. comment.code
    local at = text:find(code, 1, true)
    if at and not text:find(code, at + 1, true) then
      local first = start_left + 1 + lines_in(text:sub(1, at - 1))
      return first, first + lines_in(comment.code) - 1
    end
    return start_left + 1, end_right
  end
end

--- @param buf integer
--- @param comment vim.rvim.Comment
--- @param first integer
--- @param last integer
local function set_place(buf, comment, first, last)
  comment.first, comment.last, comment.found = first, last, true
  comment.current = text_of(buf, first, last)
  if comment.state == 'draft' then
    comment.code = comment.current
  end
  comment.changed = comment.current ~= comment.code
  if comment.state == 'sent' or comment.state == 'changed' then
    comment.state = comment.changed and 'changed' or 'sent'
  end
end

--- The comments of a loaded buffer, with the places that they have in it now.
--- @param buf integer
--- @return vim.rvim.Comment[]
local function refresh(buf)
  local known = buffer_of(buf)
  local args = work.project({ buf = buf })
  args.of_file = true
  local comments = work.call('comments.list', args).comments --- @type vim.rvim.Comment[]
  local tick = api.nvim_buf_get_changedtick(buf)
  local must_search = false
  for _, comment in ipairs(comments) do
    local first, last = marked(buf, known, comment)
    if first and last then
      set_marks(buf, known, comment.id, first, last)
      set_place(buf, comment, first, last)
    else
      comment.found = false
      must_search = must_search or known.lost[comment.id] ~= tick
    end
  end
  if must_search then
    args.lines = text_of(buf, 1, api.nvim_buf_line_count(buf))
    local found = {} --- @type table<integer, vim.rvim.Comment>
    for _, comment in ipairs(work.call('comments.find', args).comments) do
      found[comment.id] = comment.found and comment or nil
    end
    for _, comment in ipairs(comments) do
      local at = found[comment.id]
      if not comment.found and at then
        set_marks(buf, known, comment.id, at.first, at.last)
        set_place(buf, comment, at.first, at.last)
      elseif not comment.found then
        known.lost[comment.id] = tick
      end
    end
  end
  return comments
end

--- What to write so that the places of `comments` in `buf` are remembered.
--- @param buf integer
--- @param comments vim.rvim.Comment[]
--- @return table[]
local function places(buf, comments)
  local changes = {} --- @type table[]
  for _, comment in ipairs(comments) do
    if comment.found then
      local change = anchor_of(buf, comment.first, comment.last) --- @type table
      change.op, change.id = 'place', comment.id
      changes[#changes + 1] = change
    end
  end
  return changes
end

--- @param opts vim.rvim.comments.Opts?
--- @param changes table[]
--- @return table
local function change(opts, changes)
  local args = work.project(opts)
  args.changes = changes
  return work.call('comments.change', args)
end

--- Remembers the places in a buffer whose text is the one of the file.
function save(buf)
  if not buffers[buf] or not api.nvim_buf_is_loaded(buf) or vim.bo[buf].modified then
    return
  end
  local ok, err = pcall(function()
    local changes = places(buf, refresh(buf))
    if #changes > 0 then
      change({ buf = buf }, changes)
    end
  end)
  if not ok then
    vim.notify_once('rvim comments: ' .. err, vim.log.levels.WARN)
  end
end

--- The loaded buffers of the files of a project.
--- @param root string
--- @return table<string, integer> buf By the name of the file from the root on.
local function open_files(root)
  local open = {} --- @type table<string, integer>
  local prefix = root:gsub('/$', '') .. '/'
  for _, buf in ipairs(api.nvim_list_bufs()) do
    local name = api.nvim_buf_is_loaded(buf) and work.file_of(buf)
    if name then
      -- The folder without links, as the root is. The file may be a link, or not exist yet.
      local dir = vim.fs.dirname(name)
      name = vim.fs.normalize(vim.uv.fs_realpath(dir) or dir) .. '/' .. vim.fs.basename(name)
      if vim.startswith(name, prefix) then
        open[name:sub(#prefix + 1)] = buf
      end
    end
  end
  return open
end

--- Puts the comments of the loaded buffers in the place of what the file says about them.
--- @param root string
--- @param comments vim.rvim.Comment[]
--- @return vim.rvim.Comment[]
local function with_buffers(root, comments)
  local open = open_files(root)
  local seen = {} --- @type table<integer, table<integer, vim.rvim.Comment>>
  for i, comment in ipairs(comments) do
    local buf = open[comment.file]
    if buf then
      if not seen[buf] then
        seen[buf] = {}
        for _, new in ipairs(refresh(buf)) do
          seen[buf][new.id] = new
        end
      end
      comments[i] = seen[buf][comment.id] or comment
    end
  end
  return comments
end

--- Adds a comment, a draft. The buffer does not change.
---
--- @param text string
--- @param opts {buf?: integer, first?: integer, last?: integer, session?: string}? `first` and `last` count from 1.
---   Default: the line of the cursor.
--- @return vim.rvim.Comment
function M.add(text, opts)
  vim.validate('text', text, 'string')
  opts = opts or {}
  local buf = vim._resolve_bufnr(opts.buf)
  local first = opts.first or api.nvim_win_get_cursor(vim.fn.bufwinid(buf))[1]
  local last = opts.last or first
  if first < 1 or last < first or last > api.nvim_buf_line_count(buf) then
    error(('there are no lines %d to %d'):format(first, last), 0)
  end
  local known = buffer_of(buf)
  local new = anchor_of(buf, first, last) --- @type table
  new.op, new.text, new.session = 'new', text, opts.session
  local comment = change({ buf = buf }, { new }).comments[1] --- @type vim.rvim.Comment
  set_marks(buf, known, comment.id, first, last)
  comment.found = true
  return comment
end

--- The comments of a project, or only of the buffer `opts.buf`. Looks for the code in loaded buffers only: use
--- |vim.rvim.comments.locate()| for the other files.
---
--- @param opts vim.rvim.comments.Opts?
--- @return vim.rvim.Comment[]
function M.list(opts)
  if opts and opts.buf then
    return refresh(vim._resolve_bufnr(opts.buf))
  end
  local result = work.call('comments.list', work.project(opts))
  return with_buffers(result.root, result.comments)
end

--- As |vim.rvim.comments.list()| of a project, and looks for the code in the files that are not loaded too, also
--- under the new name that Git detects. Does not block.
---
--- @param opts vim.rvim.comments.Opts?
--- @param callback fun(err: string?, comments: vim.rvim.Comment[]?)
function M.locate(opts, callback)
  local args = work.project(opts)
  args.save = true
  args.open = {}
  for _, buf in ipairs(api.nvim_list_bufs()) do
    if api.nvim_buf_is_loaded(buf) then
      table.insert(args.open, work.file_of(buf))
    end
  end
  work.start('comments.locate', args, function(err, result)
    if not result then
      return callback(err)
    end
    local ok, comments = pcall(function()
      local list = work.call('comments.list', { path = args.path, cwd = args.cwd })
      local located = {} --- @type table<integer, vim.rvim.Comment>
      for _, comment in ipairs(result.comments) do
        located[comment.id] = comment
      end
      for i, comment in ipairs(list.comments) do
        list.comments[i] = located[comment.id] or comment
      end
      return with_buffers(list.root, list.comments)
    end)
    if ok then
      callback(nil, comments)
    else
      callback(comments)
    end
  end)
end

--- Changes the text of a draft.
---
--- @param id integer
--- @param text string
--- @param opts vim.rvim.comments.Opts?
function M.edit(id, text, opts)
  change(opts, { { op = 'text', id = id, text = text } })
end

--- Adds a reply of the user.
---
--- @param id integer
--- @param text string
--- @param opts vim.rvim.comments.Opts?
function M.reply(id, text, opts)
  change(opts, { { op = 'reply', id = id, text = text } })
end

--- Writes down that comments were sent to a session, all in one batch. From now on their code counts as changed when
--- it is another one than now.
---
--- @param ids integer[]
--- @param session string
--- @param opts vim.rvim.comments.Opts?
--- @return integer batch
function M.sent(ids, session, opts)
  if #ids == 0 then
    error('there is no comment to send', 0)
  end
  local result = work.call('comments.list', work.project(opts))
  local wanted = {} --- @type table<integer, true>
  for _, id in ipairs(ids) do
    wanted[id] = true
  end
  local changes = {} --- @type table[]
  local open = open_files(result.root)
  local files = {} --- @type table<string, true>
  for _, comment in ipairs(result.comments) do
    if wanted[comment.id] and open[comment.file] and not files[comment.file] then
      files[comment.file] = true
      local buf = open[comment.file]
      local here = vim.tbl_filter(function(c) --- @param c vim.rvim.Comment
        return wanted[c.id]
      end, refresh(buf))
      vim.list_extend(changes, places(buf, here))
    end
  end
  for _, id in ipairs(ids) do
    changes[#changes + 1] = { op = 'sent', id = id, session = session }
  end
  return change(opts, changes).batch
end

--- Gives comments to another session.
---
--- @param ids integer[]
--- @param session string
--- @param opts vim.rvim.comments.Opts?
function M.assign(ids, session, opts)
  change(
    opts,
    vim.tbl_map(function(id)
      return { op = 'session', id = id, session = session }
    end, ids)
  )
end

--- Marks a comment as resolved, or with `resolved` = false as open again. Only the user decides this.
---
--- @param id integer
--- @param resolved boolean?
--- @param opts vim.rvim.comments.Opts?
function M.resolve(id, resolved, opts)
  change(opts, { { op = resolved == false and 'reopened' or 'resolved', id = id } })
end

--- Removes a comment. Nothing else does.
---
--- @param id integer
--- @param opts vim.rvim.comments.Opts?
function M.delete(id, opts)
  change(opts, { { op = 'deleted', id = id } })
end

--- The root of the project, and the file that changes when a comment does, also by another process.
---
--- @param opts vim.rvim.comments.Opts?
--- @return {root: string, log: string}
function M.project(opts)
  local result = work.call('comments.list', work.project(opts))
  return { root = result.root, log = result.log }
end

return M
