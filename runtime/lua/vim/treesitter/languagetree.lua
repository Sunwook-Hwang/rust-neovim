--- @brief A [LanguageTree]() contains a tree of parsers: the root treesitter parser for {lang} and
--- any "injected" language parsers, which themselves may inject other languages, recursively.
--- For example a Lua buffer containing some Vimscript commands needs multiple parsers to fully
--- understand its contents.
---
--- To create a LanguageTree (parser object) for a given buffer and language, use:
---
--- ```lua
--- local parser = vim.treesitter.get_parser(bufnr, lang)
--- ```
---
--- (where `bufnr=0` means current buffer). `lang` defaults to 'filetype'.
--- Note: currently the parser is retained for the lifetime of a buffer but this may change;
--- a plugin should keep a reference to the parser object if it wants incremental updates.
---
--- Whenever you need to access the current syntax tree, parse the buffer:
---
--- ```lua
--- local tree = parser:parse({ start_row, end_row })
--- ```
---
--- This returns a table of immutable |treesitter-tree| objects representing the current state of
--- the buffer. When the plugin wants to access the state after a (possible) edit it must call
--- `parse()` again. If the buffer wasn't edited, the same tree will be returned again without extra
--- work. If the buffer was parsed before, incremental parsing will be done of the changed parts.
---
--- Note: To use the parser directly inside a |nvim_buf_attach()| Lua callback, you must call
--- |vim.treesitter.get_parser()| before you register your callback. But preferably parsing
--- shouldn't be done directly in the change callback anyway as they will be very frequent. Rather
--- a plugin that does any kind of analysis on a tree should use a timer to throttle too frequent
--- updates.
---

-- Debugging:
--
-- vim.g.__ts_debug levels:
--    - 1. Messages from languagetree.lua
--    - 2. Parse messages from treesitter
--    - 2. Lex messages from treesitter
--
-- Log file can be found in stdpath('log')/treesitter.log

local query = require('vim.treesitter.query') -- rvim: modified (Apache-2.0 4(b)): parses, injections and highlights ahead run in the worker pool
local language = require('vim.treesitter.language')
local Range = require('vim.treesitter._range')

--- The parse of a region on the worker thread. All callers that need the region wait for the same one.
---@class vim.treesitter.BackgroundParse
---@field id integer
---@field tick integer The changedtick of the text that is parsed.
---@field status integer 0: runs, 1: done, 2: its time is used up and it can go on, -1: no result
---@field waiting { state: ParserThreadState, step: fun() }[]
---@field sharers integer How many waited when it stopped last.
---@field tree TSTree? Until one of the callers has taken it.
---@field changes Range6[]?
---@field guard userdata

local rvim_ts_async_wake = nil
local rvim_ts_running = {} ---@type table<integer, vim.treesitter.BackgroundParse>

--- Notes how a background parse stopped, and lets those go on that wait for it. nvim parses in the steps
--- of the callers, so each of them pays a part of the time.
---@param job vim.treesitter.BackgroundParse
---@param status integer
---@param tree? TSTree
---@param changes? Range6[]
---@param elapsed? number
local function settle_rvim_job(job, status, tree, changes, elapsed)
  rvim_ts_running[job.id] = nil
  job.status, job.tree, job.changes, job.elapsed = status, tree, changes, elapsed
  local waiting = job.waiting
  job.waiting = {}
  job.sharers = math.max(#waiting, 1)
  for _, waiter in ipairs(waiting) do
    waiter.state.background_time = (waiter.state.background_time or 0) + (elapsed or 0) / #waiting
    waiter.state.is_out_of_time = status == 2
    vim.schedule(waiter.step)
  end
end

local function get_rvim_ts_async_wake()
  if not rvim_ts_async_wake then
    rvim_ts_async_wake = vim.uv.new_async(vim.schedule_wrap(function()
      local ready = {} ---@type integer[]
      for job_id in pairs(rvim_ts_running) do
        if vim.rvim.ts_parse_async_is_ready(job_id) then
          ready[#ready + 1] = job_id
        end
      end
      table.sort(ready)
      for _, job_id in ipairs(ready) do
        settle_rvim_job(rvim_ts_running[job_id], vim.rvim.ts_parse_async_take(job_id))
      end
    end))
    rvim_ts_async_wake:unref()
  end
  return rvim_ts_async_wake
end

---@param job vim.treesitter.BackgroundParse
local function cancel_rvim_job(job)
  vim.rvim.ts_parse_async_cancel(job.id)
  settle_rvim_job(job, -1)
end

--- Cancels the background parses of a LanguageTree. Whoever waits for one goes on without it.
local function cancel_rvim_own_jobs(tree)
  local jobs = tree._rvim_bg_jobs
  if jobs then
    tree._rvim_bg_jobs = nil
    for _, job in pairs(jobs) do
      cancel_rvim_job(job)
    end
  end
end

local function cancel_rvim_bg_jobs(tree)
  cancel_rvim_own_jobs(tree)
  for _, child in pairs(tree._children) do
    cancel_rvim_bg_jobs(child)
  end
end

--- Gives up what is prepared around the screen.
local function cancel_rvim_ahead(tree)
  local ahead = tree._rvim_ahead
  if ahead then
    tree._rvim_ahead = nil
    cancel_rvim_bg_jobs(ahead)
  end
end
local rvim = vim.rvim
local rvim_compile_inj_plan = rvim and rvim.ts_compile_injection_plan
local rvim_match_injections = rvim and rvim.ts_match_injections
local hrtime = vim.uv.hrtime

-- Parse in 3ms chunks.
local default_parse_timeout_ns = 3 * 1000000
-- A text of so many bytes may be parsed in one chunk.
local short_text_bytes = 64 * 1024
-- What is not on the screen may take this long at a time in the main thread.
local ahead_timeout_ns = 1000000

--- The ranges of a region as a text to look it up by.
---@param region Range6[]
---@return string
local function region_key(region)
  local parts = {} ---@type string[]
  for i, range in ipairs(region) do
    parts[i] = table.concat(range, ',')
  end
  return table.concat(parts, ';')
end

--- How long a background parse may run. nvim looks at the time after each chunk.
---@param thread_state ParserThreadState
---@param sharers integer How many callers pay for it.
---@return number
local function background_budget(thread_state, sharers)
  local left = math.max(thread_state.time_left or math.huge, 0) * sharers
  return (math.floor(left / default_parse_timeout_ns) + 1) * default_parse_timeout_ns
end

---@type Range2[]
local entire_document_range = {
  {
    0,
    math.huge --[[@as integer]],
  },
}

---@alias TSCallbackName
---| 'changedtree'
---| 'bytes'
---| 'detach'
---| 'child_added'
---| 'child_removed'

---@alias TSCallbackNameOn
---| 'on_changedtree'
---| 'on_bytes'
---| 'on_detach'
---| 'on_child_added'
---| 'on_child_removed'

---@class ParserThreadState
---@field timeout integer?
---@field time_left number? What is left of 'redrawtime', in nanoseconds.
---@field background_time number? The time of background parses that is not counted yet.
---@field is_out_of_time boolean? A background parse stopped because its time was used up.

--- @type table<TSCallbackNameOn,TSCallbackName>
local TSCallbackNames = {
  on_changedtree = 'changedtree',
  on_bytes = 'bytes',
  on_detach = 'detach',
  on_child_added = 'child_added',
  on_child_removed = 'child_removed',
}

---@nodoc
---@class vim.treesitter.LanguageTree
---@field private _callbacks table<TSCallbackName,function[]> Callback handlers
---@field package _callbacks_rec table<TSCallbackName,function[]> Callback handlers (recursive)
---@field private _children table<string,vim.treesitter.LanguageTree> Injected languages
---@field private _injection_query vim.treesitter.Query Queries defining injected languages
---@field private _processed_injection_region Range[]? Range for which injections have been processed
---@field private _opts table Options
---@field private _parser TSParser Parser for language
---Table of regions for which the tree is currently running an async parse
---@field private _ranges_being_parsed table<string, boolean>
---Table of callback queues, keyed by each region for which the callbacks should be run
---@field private _cb_queues table<string, fun(err?: string, trees?: table<integer, TSTree>)[]>
---@field private _regions table<integer, Range6[]>?
---The total number of regions. Since _regions can have holes, we cannot simply read this value from #_regions.
---@field private _num_regions integer
---List of regions this tree should manage and parse. If nil then regions are
---taken from _trees. This is mostly a short-lived cache for included_regions()
---@field private _lang string Language name
---@field private _parent? vim.treesitter.LanguageTree Parent LanguageTree
---@field private _source (integer|string) Buffer or string to parse
---@field private _trees table<integer, TSTree> Reference to parsed tree (one for each language).
---Each key is the index of region, which is synced with _regions and _valid.
---@field private _valid_regions table<integer,true> Set of valid region IDs.
---@field private _num_valid_regions integer Number of valid regions
---@field private _is_entirely_valid boolean Whether the entire tree (excluding children) is valid.
---@field private _rvim_region_gen integer Changes whenever the meaning of a region index changes.
---@field private _rvim_tree_gen integer Changes whenever a tree or a region changes.
---@field private _rvim_halted integer? Region whose unfinished parse `_parser` holds.
---@field private _rvim_long table<integer, true> Regions whose last parse took longer than one time slice.
---@field private _rvim_bg_jobs table<integer, vim.treesitter.BackgroundParse>? By region.
---@field private _rvim_ahead vim.treesitter.LanguageTree? The trees around the screen, see `_look_ahead()`.
---@field private _rvim_is_ahead boolean? This is such a tree.
---@field private _rvim_untold { [1]: Range6[], [2]: TSTree }[]? What the 'changedtree' callbacks have to hear yet.
---@field private _rvim_known table<string, table<string, TSTree>>? By language and region: trees that need no parse.
---@field private _rvim_inside_tick integer? The changedtick of the last parse of the root, if one was inside of a change that may go on.
---@field private _logger? fun(logtype: string, msg: string)
---@field private _logfile? file*
local LanguageTree = {}

---Optional arguments:
---@class vim.treesitter.LanguageTree.new.Opts
---@inlinedoc
---@field queries? table<string,string>  -- Deprecated
---@field injections? table<string,string>

LanguageTree.__index = LanguageTree

--- @nodoc
---
--- LanguageTree contains a tree of parsers: the root treesitter parser for {lang} and any
--- "injected" language parsers, which themselves may inject other languages, recursively.
---
---@param source (integer|string) Buffer or text string to parse
---@param lang string Root language of this tree
---@param opts vim.treesitter.LanguageTree.new.Opts?
---@return vim.treesitter.LanguageTree parser object
function LanguageTree.new(source, lang, opts)
  assert(language.add(lang))
  opts = opts or {}

  if source == 0 then
    source = vim.api.nvim_get_current_buf()
  end

  local injections = opts.injections or {}

  --- @class vim.treesitter.LanguageTree
  local self = {
    _source = source,
    _lang = lang,
    _children = {},
    _trees = {},
    _opts = opts,
    _injection_query = injections[lang] and query.parse(lang, injections[lang])
      or query.get(lang, 'injections'),
    _processed_injection_region = nil,
    _valid_regions = {},
    _num_valid_regions = 0,
    _num_regions = 1,
    _rvim_region_gen = 0,
    _rvim_tree_gen = 0,
    _rvim_long = {},
    _is_entirely_valid = false,
    _parser = vim._create_ts_parser(lang),
    _ranges_being_parsed = {},
    _cb_queues = {},
    _callbacks = {},
    _callbacks_rec = {},
  }

  setmetatable(self, LanguageTree)

  if vim.g.__ts_debug and type(vim.g.__ts_debug) == 'number' then
    self:_set_logger()
    self:_log('START')
  end

  for _, name in pairs(TSCallbackNames) do
    self._callbacks[name] = {}
    self._callbacks_rec[name] = {}
  end

  return self
end

--- @private
function LanguageTree:_set_logger()
  local source = self:source()
  source = type(source) == 'string' and 'text' or tostring(source)

  local lang = self:lang()

  local logdir = vim.fn.stdpath('log') --[[@as string]]

  vim.fn.mkdir(logdir, 'p')
  local logfilename = vim.fs.joinpath(logdir, 'treesitter.log')

  local logfile, openerr = io.open(logfilename, 'a+')

  if not logfile or openerr then
    error(string.format('Could not open file (%s) for logging: %s', logfilename, openerr))
    return
  end

  self._logfile = logfile

  self._logger = function(logtype, msg)
    self._logfile:write(string.format('%s:%s:(%s) %s\n', source, lang, logtype, msg))
    self._logfile:flush()
  end

  local log_lex = vim.g.__ts_debug >= 3
  local log_parse = vim.g.__ts_debug >= 2
  self._parser:_set_logger(log_lex, log_parse, self._logger)
end

---Measure execution time of a function, in nanoseconds.
---@generic R1, R2, R3
---@param f fun(): R1, R2, R3
---@return number, R1, R2, R3
local function tcall(f, ...)
  local start = hrtime()
  ---@diagnostic disable-next-line
  local r = { f(...) }
  --- @type number
  local duration = hrtime() - start
  --- @diagnostic disable-next-line: redundant-return-value
  return duration, unpack(r)
end

---@private
---@param ... any
function LanguageTree:_log(...)
  if not self._logger then
    return
  end

  if not vim.g.__ts_debug or vim.g.__ts_debug < 1 then
    return
  end

  local args = { ... }
  if type(args[1]) == 'function' then
    args = { args[1]() }
  end

  local info = debug.getinfo(2, 'nl')
  local nregions = vim.tbl_count(self:included_regions())
  local prefix =
    string.format('%s:%d: (#regions=%d) ', info.name or '???', info.currentline or 0, nregions)

  local msg = { prefix }
  for _, x in ipairs(args) do
    if type(x) == 'string' then
      msg[#msg + 1] = x
    else
      msg[#msg + 1] = vim.inspect(x, { newline = ' ', indent = '' })
    end
  end
  self._logger('nvim', table.concat(msg, ' '))
end

--- Invalidates this parser and its children.
---
--- Should only be called when the tracked state of the LanguageTree is not valid against the parse
--- tree in treesitter. Doesn't clear filesystem cache. Called often, so needs to be fast.
---@param reload boolean|nil
function LanguageTree:invalidate(reload)
  self._rvim_invalidate_gen = (self._rvim_invalidate_gen or 0) + 1
  cancel_rvim_bg_jobs(self)
  cancel_rvim_ahead(self)
  self._valid_regions = {}
  self._num_valid_regions = 0
  self._is_entirely_valid = false
  self:_regions_changed()

  -- buffer was reloaded, reparse all trees
  if reload then
    self._rvim_untold = nil
    self._rvim_inside_tick = nil
    for _, t in pairs(self._trees) do
      self:_do_callback('changedtree', t:included_ranges(true), t)
    end
    self._trees = {}
  end

  for _, child in pairs(self._children) do
    child:invalidate(reload)
  end
end

--- Returns all trees of the regions parsed by this parser.
--- Does not include child languages.
--- The result is list-like if
--- * this LanguageTree is the root, in which case the result is empty or a singleton list; or
--- * the root LanguageTree is fully parsed.
---
---@return table<integer, TSTree>
function LanguageTree:trees()
  return self._trees
end

--- Gets the language of this tree node.
--- @return string
function LanguageTree:lang()
  return self._lang
end

--- @param region Range6[]
--- @param range? boolean|Range|Range[]
--- @return boolean
local function intercepts_region(region, range)
  if #region == 0 then
    return true
  end

  if range == nil then
    return false
  end

  if type(range) == 'boolean' then
    return range
  end

  local is_range_list = type(range[1]) == 'table'
  for _, r in ipairs(region) do
    if is_range_list then
      for _, inner_range in ipairs(range) do
        ---@cast inner_range Range
        if Range.intercepts(r, inner_range) then
          return true
        end
      end
    elseif Range.intercepts(r, range) then
      return true
    end
  end

  return false
end

--- @param region1 Range6[]
--- @param region2 Range|Range[]
--- @return boolean
local function contains_region(region1, region2)
  if type(region2[1]) ~= 'table' then
    region2 = { region2 }
  end

  -- TODO: Combine intersection ranges in region1
  local i, j, len1, len2 = 1, 1, #region1, #region2
  while i <= len1 and j <= len2 do
    local r1 = { Range.unpack4(region1[i]) }
    local r2 = { Range.unpack4(region2[j]) }

    if Range.contains(r1, r2) then
      j = j + 1
    elseif Range.cmp_pos.lt(r1[3], r1[4], r2[1], r2[2]) then
      i = i + 1
    else
      return false -- r1 starts after r2 starts and thus can't cover it
    end
  end

  return j > len2
end

--- Returns whether this LanguageTree is valid, i.e., |LanguageTree:trees()| reflects the latest
--- state of the source. If invalid, user should call |LanguageTree:parse()|.
---@param exclude_children boolean? whether to ignore the validity of children (default `false`)
---@param range Range|Range[]? range (or list of ranges, sorted by starting point in ascending order) to check for validity
---@return boolean
function LanguageTree:is_valid(exclude_children, range)
  local valid_regions = self._valid_regions

  if not self._is_entirely_valid then
    if not range then
      return false
    end
    -- TODO: Efficiently search for possibly intersecting regions using a binary search
    for i, region in pairs(self:included_regions()) do
      if
        not valid_regions[i]
        and (
          intercepts_region(region, range)
          or (self._trees[i] and intercepts_region(self._trees[i]:included_ranges(false), range))
        )
      then
        return false
      end
    end
  end

  if not exclude_children then
    if
      not self._processed_injection_region
      or not contains_region(self._processed_injection_region, range or entire_document_range)
    then
      return false
    end

    for _, child in pairs(self._children) do
      if not child:is_valid(exclude_children, range) then
        return false
      end
    end
  end

  return true
end

--- Returns a map of language to child tree.
--- @return table<string,vim.treesitter.LanguageTree>
function LanguageTree:children()
  return self._children
end

--- Returns the source content of the language tree (bufnr or string).
--- @return integer|string
function LanguageTree:source()
  return self._source
end

--- The region list or the text of its regions changed: a parse that is suspended now must not store
--- its tree, and the parser must not continue it.
---
--- @private
function LanguageTree:_regions_changed()
  self._rvim_region_gen = self._rvim_region_gen + 1
  self._rvim_tree_gen = self._rvim_tree_gen + 1
  self._rvim_halted = nil
  self._parser:reset()
  cancel_rvim_own_jobs(self)
end

--- The background parse of region {i}: the one that there is, or a new one if the region is large.
--- (Every such parse takes a snapshot of the whole buffer.)
---
--- @private
--- @param i integer
--- @param ranges Range6[]
--- @param thread_state ParserThreadState
--- @param is_halted boolean? A parse in this thread has used up its time slice.
--- @return vim.treesitter.BackgroundParse?
function LanguageTree:_get_background_parse(i, ranges, thread_state, is_halted)
  local source = self._source
  if
    thread_state.timeout == nil
    or vim.g._ts_force_sync_parsing
    or type(source) ~= 'number'
    or not (rvim and rvim.ts_parse_async_start)
  then
    return
  end
  ---@cast source integer
  local jobs = self._rvim_bg_jobs or {}
  local tick = vim.api.nvim_buf_get_changedtick(source)
  local job = jobs[i]
  if job and job.tick == tick then
    return job
  elseif job then
    jobs[i] = nil
    cancel_rvim_job(job)
  end

  local last = ranges[#ranges]
  local line_count = last and last[4] - ranges[1][1] + 1 or vim.api.nvim_buf_line_count(source)
  local is_long = self._rvim_long[i]
  if
    not (
      is_halted
      or is_long
      or (self._trees[i] == nil and line_count >= 2000)
      or (self._rvim_large_edit and line_count >= 1000)
    )
  then
    return
  end

  local id = rvim.ts_parse_async_start(
    self._parser,
    self._trees[i],
    source,
    true,
    get_rvim_ts_async_wake(),
    background_budget(thread_state, 1)
  )
  if not id then
    return
  end
  job = { id = id, tick = tick, status = 0, waiting = {}, sharers = 1, guard = newproxy(true) }
  -- A parse that stopped keeps its text until somebody goes on with it.
  getmetatable(job.guard).__gc = function()
    rvim.ts_parse_async_cancel(id)
  end
  jobs[i] = job
  self._rvim_bg_jobs = jobs
  rvim_ts_running[id] = job

  -- What needs no more than one chunk is parsed at once.
  if
    not is_halted
    and (
      self._trees[i]
      or (last and last[6] - ranges[1][3] or vim.api.nvim_buf_get_offset(source, line_count))
        <= short_text_bytes
    )
  then
    local t0 = hrtime()
    -- Nobody waits for a parse that will not be done within the time slice.
    local wait = is_long and ahead_timeout_ns or thread_state.timeout
    local status, tree, changes, elapsed = rvim.ts_parse_async_take(id, wait)
    thread_state.background_time = (thread_state.background_time or 0) - (hrtime() - t0)
    if status ~= 0 then
      settle_rvim_job(job, status, tree, changes, elapsed)
      thread_state.background_time = thread_state.background_time + (elapsed or 0)
    end
    if status == 2 then
      coroutine.yield(self._trees, false)
    end
  end
  return job
end

--- Parse region {i} on a background thread when the region is large, yielding until it is done.
---
--- @private
--- @param i integer
--- @param ranges Range6[]
--- @param thread_state ParserThreadState
--- @return number? parse_time
--- @return TSTree? tree `nil` if there is no background parse, it was cancelled, or another caller has the tree
--- @return Range6[]? tree_changes
function LanguageTree:_parse_region_in_background(i, ranges, thread_state)
  local t0 = hrtime()
  local job = self:_get_background_parse(i, ranges, thread_state)
  if not job then
    return
  end
  local parse_time = hrtime() - t0

  while job.status == 0 or job.status == 2 do
    if job.status == 2 then
      job.status = 0
      rvim_ts_running[job.id] = job
      rvim.ts_parse_async_resume(job.id, background_budget(thread_state, job.sharers))
    end
    coroutine.yield(self._trees, false, job)
  end

  if self._rvim_bg_jobs and self._rvim_bg_jobs[i] == job then
    self._rvim_bg_jobs[i] = nil
  end
  local tree, changes = job.tree, job.changes
  job.tree = nil
  if (job.elapsed or 0) < default_parse_timeout_ns then
    self._rvim_long[i] = nil
  end
  -- nvim looks at the time after the chunk that ends a long parse.
  if thread_state.time_left < 0 then
    parse_time = thread_state.timeout
  end
  return parse_time, tree, changes
end

--- Parse region {i}, yielding whenever the time slice is used up.
---
--- @private
--- @param i integer
--- @param ranges Range6[]
--- @param thread_state ParserThreadState
--- @return number? parse_time `nil` if the region was replaced or parsed by others while this waited
--- @return TSTree? tree
--- @return Range6[]? tree_changes
function LanguageTree:_parse_region(i, ranges, thread_state)
  local known = self._rvim_known and self._rvim_known[self._lang]
  local known_tree = known and known[region_key(ranges)]
  if known_tree then
    return 0, known_tree, {}
  end
  local gen = self._rvim_region_gen
  if not self._rvim_halted then
    self._parser:set_included_ranges(ranges)
    local parse_time, tree, tree_changes = self:_parse_region_in_background(i, ranges, thread_state)
    if
      self._rvim_region_gen ~= gen
      or self._valid_regions[i]
      or (not tree and self._rvim_halted)
    then
      return
    elseif tree then
      return parse_time, tree, tree_changes
    end
    self._parser:set_included_ranges(ranges)
  end

  while true do
    local parse_time, tree, tree_changes = tcall(
      self._parser.parse,
      self._parser,
      self._trees[i],
      self._source,
      true,
      thread_state.timeout
    )
    if tree then
      self._rvim_halted = nil
      return parse_time, tree, tree_changes
    end
    self._rvim_halted = i
    self._rvim_long[i] = true
    -- It takes longer than nvim lets the user wait. A worker does it from the start, and this thread is free.
    if self:_get_background_parse(i, ranges, thread_state, true) then
      self._rvim_halted = nil
      self._parser:reset()
      parse_time, tree, tree_changes = self:_parse_region_in_background(i, ranges, thread_state)
      if self._rvim_region_gen ~= gen or self._valid_regions[i] or not tree then
        return
      end
      return parse_time, tree, tree_changes
    end
    coroutine.yield(self._trees, false)
    if self._rvim_region_gen ~= gen or self._valid_regions[i] then
      return
    end
  end
end

--- Callbacks can ask for a parse while a command changes the text: `on_bytes` was called for text that
--- is not there yet, or the other way round.
---
--- @private
--- @param old_tree TSTree? What the tree of the root was before its parse.
function LanguageTree:_note_parse_inside_change(old_tree)
  local source = self._source
  if self._parent or type(source) ~= 'number' or not rvim then
    return
  end
  ---@cast source integer
  local tick = vim.api.nvim_buf_get_changedtick(source)
  if self._rvim_inside_tick then
    self._rvim_inside_tick = tick
  elseif not rvim.ts_tree_describes(old_tree, source) then
    self._rvim_inside_tick = tick
    vim.schedule(function()
      self:_settle_text()
    end)
  end
end

--- The command that asked for a parse inside of its change is done.
---
--- @private
function LanguageTree:_settle_text()
  local tick = self._rvim_inside_tick
  if not tick then
    return
  end
  local source = self._source --[[@as integer]]
  if
    vim.api.nvim_buf_is_loaded(source)
    and tick == vim.api.nvim_buf_get_changedtick(source)
    and rvim.ts_tree_describes(self._trees[1], source)
  then
    self._rvim_inside_tick = nil
  else
    self:invalidate(true)
  end
end

--- Tells of the trees that came at the end of a time slice.
---
--- @private
function LanguageTree:_tell_changes()
  local untold = self._rvim_untold
  self._rvim_untold = nil
  for _, change in ipairs(untold or {}) do
    self:_do_callback('changedtree', change[1], change[2])
  end
  for _, child in pairs(self._children) do
    child:_tell_changes()
  end
end

--- @private
--- @param range boolean|Range|Range[]?
--- @param thread_state ParserThreadState
--- @return Range6[] changes
--- @return integer no_regions_parsed
--- @return number total_parse_time
function LanguageTree:_parse_regions(range, thread_state)
  local changes = {}
  local no_regions_parsed = 0
  local total_parse_time = 0

  -- Other parses of this LanguageTree can run whenever this one yields, and they can replace the
  -- list of regions. An index only means something in the list it was taken from: start again then.
  local restart ---@type boolean
  repeat
    restart = false
    -- If there are no ranges, set to an empty list
    -- so the included ranges in the parser are cleared.
    for i, ranges in pairs(self:included_regions()) do
      if
        not self._valid_regions[i]
        and (
          intercepts_region(ranges, range)
          or (self._trees[i] and intercepts_region(self._trees[i]:included_ranges(false), range))
        )
      then
        -- The parser holds one unfinished parse at most: finish that one first.
        local halted = self._rvim_halted
        if halted and halted ~= i then
          i, ranges, restart = halted, self:included_regions()[halted], true
        end

        local parse_time, tree, tree_changes = self:_parse_region(i, ranges, thread_state)
        if not tree then
          restart = true
          break
        end

        -- nvim tells of a tree after it waited. Who asked for the parse registers its callbacks while it waits.
        if thread_state.timeout and parse_time >= thread_state.timeout then
          self._rvim_untold = self._rvim_untold or {}
          table.insert(self._rvim_untold, { tree_changes, tree })
        else
          self:_do_callback('changedtree', tree_changes, tree)
        end
        self:_note_parse_inside_change(self._trees[i])
        self._trees[i] = tree
        self._rvim_tree_gen = self._rvim_tree_gen + 1
        -- Need to run injections when we parsed something
        self._processed_injection_region = nil
        vim.list_extend(changes, tree_changes)

        total_parse_time = total_parse_time + parse_time
        no_regions_parsed = no_regions_parsed + 1
        if not self._valid_regions[i] then
          self._valid_regions[i] = true
          self._num_valid_regions = self._num_valid_regions + 1
        end

        if self._num_valid_regions == self._num_regions then
          self._is_entirely_valid = true
          self._rvim_large_edit = nil
        end

        local gen = self._rvim_region_gen
        self:_subtract_time(thread_state, parse_time)
        if restart or self._rvim_region_gen ~= gen then
          restart = true
          break
        end
      end
    end
  until not restart

  return changes, no_regions_parsed, total_parse_time
end

--- Starts the parse of the regions that have no tree in the workers, for many or much text. Their trees are
--- ready then for the parse of each region.
---
--- @private
--- @param range boolean|Range|Range[]?
--- @param thread_state ParserThreadState
--- @return vim.treesitter.BackgroundParse?
function LanguageTree:_start_regions(range, thread_state)
  local source = self._source
  if
    thread_state.timeout == nil
    or vim.g._ts_force_sync_parsing
    or type(source) ~= 'number'
    or self._logger
    or self._is_entirely_valid
    or not (rvim and rvim.ts_parse_regions_start)
  then
    return
  end
  ---@cast source integer
  local known = self._rvim_known and self._rvim_known[self._lang]
  local wanted, bytes = {}, 0
  for i, ranges in pairs(self:included_regions()) do
    if
      not self._valid_regions[i]
      and not self._trees[i]
      and #ranges > 0
      and intercepts_region(ranges, range)
      and not (known and known[region_key(ranges)])
    then
      wanted[#wanted + 1] = ranges
      bytes = bytes + ranges[#ranges][6] - ranges[1][3]
    end
  end
  if #wanted == 0 or not self._rvim_is_ahead and #wanted < 32 and bytes < short_text_bytes / 4 then
    return
  end

  local id = rvim.ts_parse_regions_start(
    self._parser,
    source,
    wanted,
    get_rvim_ts_async_wake(),
    background_budget(thread_state, 1),
    self._rvim_is_ahead
  )
  if not id then
    return
  end
  local tick = vim.api.nvim_buf_get_changedtick(source)
  local job = { id = id, tick = tick, status = 0, waiting = {}, sharers = 1 }
  self._rvim_bg_jobs = self._rvim_bg_jobs or {}
  self._rvim_bg_jobs['regions' .. id] = job
  rvim_ts_running[id] = job
  return job
end

--- Parses the regions of all children side by side.
---
--- @private
--- @param range boolean|Range|Range[]?
--- @param thread_state ParserThreadState
function LanguageTree:_parse_children_ahead(range, thread_state)
  local jobs = {} ---@type table<vim.treesitter.LanguageTree, vim.treesitter.BackgroundParse>
  for _, child in pairs(self._children) do
    jobs[child] = child:_start_regions(range, thread_state)
  end
  for child, job in pairs(jobs) do
    child:_wait_for_job('regions' .. job.id, job, thread_state)
  end
end

--- Waits for {job}, for one time slice in this thread.
---
--- @private
--- @param key string
--- @param job vim.treesitter.BackgroundParse
--- @param thread_state ParserThreadState
function LanguageTree:_wait_for_job(key, job, thread_state)
  if job.status == 0 and not self._rvim_is_ahead and thread_state.timeout > 0 then
    local time, status, result, changes, elapsed =
      tcall(rvim.ts_parse_async_take, job.id, thread_state.timeout)
    if status ~= 0 then
      settle_rvim_job(job, status, result, changes, elapsed)
    end
    self:_subtract_time(thread_state, time)
  end
  while job.status == 0 do
    coroutine.yield(self._trees, false, job)
  end
  if self._rvim_bg_jobs then
    self._rvim_bg_jobs[key] = nil
  end
end

--- Lets a worker look for the embedded languages of a long text: a query with `injection.combined` goes over all of
--- it after each edit.
---
--- @private
--- @param tree TSTree
--- @param plan userdata
--- @param first integer
--- @param last integer
--- @param thread_state ParserThreadState
--- @return table[]? matches `nil` if this thread has to look.
function LanguageTree:_scan_in_background(tree, plan, first, last, thread_state)
  local source = self._source --[[@as integer]]
  if
    thread_state.timeout == nil
    or vim.g._ts_force_sync_parsing
    or not rvim.ts_match_injections_start
    or last - first < 2000
  then
    return
  end
  local id = rvim.ts_match_injections_start(
    source,
    tree,
    self._injection_query.query,
    plan,
    first,
    last,
    self._parent ~= nil,
    get_rvim_ts_async_wake(),
    self._rvim_is_ahead
  )
  if not id then
    return
  end
  local tick = vim.api.nvim_buf_get_changedtick(source)
  local job = { id = id, tick = tick, status = 0, waiting = {}, sharers = 1 }
  local key = 'injections' .. id
  self._rvim_bg_jobs = self._rvim_bg_jobs or {}
  self._rvim_bg_jobs[key] = job
  rvim_ts_running[id] = job
  self:_wait_for_job(key, job, thread_state)
  return job.status == 1 and job.tree or nil
end

--- @private
--- @param injections_by_lang table<string, Range6[][]>
function LanguageTree:_add_injections(injections_by_lang)
  local seen_langs = {} ---@type table<string,boolean>

  for lang, injection_regions in pairs(injections_by_lang) do
    local has_lang = pcall(language.add, lang)

    -- Child language trees should just be ignored if not found, since
    -- they can depend on the text of a node. Intermediate strings
    -- would cause errors for unknown parsers.
    if has_lang then
      local child = self._children[lang]

      if not child then
        child = self:add_child(lang)
      end

      child:set_included_regions(injection_regions)
      seen_langs[lang] = true
    end
  end

  for lang, _ in pairs(self._children) do
    if not seen_langs[lang] then
      self:remove_child(lang)
    end
  end
end

--- @param range boolean|Range|Range[]?
--- @return string
local function range_to_string(range)
  if type(range) ~= 'table' then
    return tostring(range)
  end
  if type(range[1]) ~= 'table' then
    return table.concat(range, ',')
  end
  ---@cast range Range[]
  local str = ''
  for i, r in ipairs(range) do
    if i > 1 then
      str = str .. '|'
    end
    str = str .. table.concat(r, ',')
  end
  return str
end

--- @private
--- @param range boolean|Range?
--- @param callback fun(err?: string, trees?: table<integer, TSTree>)
function LanguageTree:_push_async_callback(range, callback)
  local key = range_to_string(range)
  self._cb_queues[key] = self._cb_queues[key] or {}
  local queue = self._cb_queues[key]
  queue[#queue + 1] = callback
end

--- @private
--- @param range boolean|Range?
--- @param err? string
--- @param trees? table<integer, TSTree>
function LanguageTree:_run_async_callbacks(range, err, trees)
  local key = range_to_string(range)
  for _, cb in ipairs(self._cb_queues[key]) do
    cb(err, trees)
  end
  self._ranges_being_parsed[key] = nil
  self._cb_queues[key] = nil
end

--- Run an asynchronous parse, calling {on_parse} when complete.
---
--- @private
--- @param range boolean|Range?
--- @param on_parse fun(err?: string, trees?: table<integer, TSTree>)
--- @return table<integer, TSTree>? trees the list of parsed trees, if parsing completed synchronously
function LanguageTree:_async_parse(range, on_parse)
  self:_push_async_callback(range, on_parse)

  -- If we are already running an async parse, just queue the callback.
  local range_string = range_to_string(range)
  if not self._ranges_being_parsed[range_string] then
    self._ranges_being_parsed[range_string] = true
  else
    return
  end

  local source = self._source
  local is_buffer_parser = type(source) == 'number'
  local buf = is_buffer_parser and vim.b[source] or nil
  local ct = is_buffer_parser and buf.changedtick or nil
  local total_parse_time = 0
  local redrawtime = vim.o.redrawtime * 1000000

  local thread_state = {} ---@type ParserThreadState

  local invalidate_gen = self._rvim_invalidate_gen
  ---@type fun(): table<integer, TSTree>, boolean, vim.treesitter.BackgroundParse?
  local parse = coroutine.wrap(self._parse)

  local function step()
    total_parse_time = total_parse_time + (thread_state.background_time or 0)
    thread_state.background_time = nil
    if not is_buffer_parser or vim.api.nvim_buf_is_loaded(source --[[@as integer]]) then
      self:_tell_changes()
    end
    if is_buffer_parser then
      if
        not vim.api.nvim_buf_is_valid(source --[[@as number]])
      then
        cancel_rvim_bg_jobs(self)
        return nil
      end

      -- If buffer was changed in the middle of parsing, reset parse state
      if buf.changedtick ~= ct then
        if self._rvim_is_ahead then
          return nil -- there is another one for the new text
        end
        ct = buf.changedtick
        total_parse_time = 0
        parse = coroutine.wrap(self._parse)
      end
    end
    if self._rvim_invalidate_gen ~= invalidate_gen then
      invalidate_gen = self._rvim_invalidate_gen
      parse = coroutine.wrap(self._parse)
    end
    if thread_state.is_out_of_time and total_parse_time > redrawtime then
      self:_run_async_callbacks(range, 'TIMEOUT', nil)
      return nil
    end
    thread_state.is_out_of_time = nil

    thread_state.timeout = not vim.g._ts_force_sync_parsing and default_parse_timeout_ns or nil
    if self._rvim_is_ahead then
      thread_state.timeout = ahead_timeout_ns
    end
    thread_state.time_left = redrawtime - total_parse_time
    local parse_time, trees, finished, job = tcall(parse, self, range, thread_state)
    total_parse_time = total_parse_time + parse_time

    if finished then
      self:_run_async_callbacks(range, nil, trees)
      return trees
    elseif total_parse_time + (thread_state.background_time or 0) > redrawtime then
      self:_tell_changes()
      self:_run_async_callbacks(range, 'TIMEOUT', nil)
      return nil
    elseif job and job.status == 0 then
      job.waiting[#job.waiting + 1] = { state = thread_state, step = step }
    else
      vim.schedule(step)
    end
  end

  return step()
end

--- Recursively parse all regions in the language tree using |treesitter-parsers|
--- for the corresponding languages and run injection queries on the parsed trees
--- to determine whether child trees should be created and parsed.
---
--- Any region with empty range (`{}`, typically only the root tree) is always parsed;
--- otherwise (typically injections) only if it intersects {range} (or if {range} is `true`).
---
--- @param range? boolean|Range|Range[]: Parse this range (or list of ranges, sorted by starting
---     point in ascending order) in the parser's source.
---     Set to `true` to run a complete parse of the source (Note: Can be slow!)
---     Set to `false|nil` to only parse regions with empty ranges (typically
---     only the root tree without injections).
--- @param on_parse fun(err?: string, trees?: table<integer, TSTree>)? Function invoked when parsing completes.
---     When provided and `vim.g._ts_force_sync_parsing` is not set, parsing will run
---     asynchronously. The first argument to the function is a string representing the error type,
---     in case of a failure (currently only possible for timeouts). The second argument is the list
---     of trees returned by the parse (upon success), or `nil` if the parse timed out (determined
---     by 'redrawtime').
---
---     If parsing was still able to finish synchronously (within 3ms), `parse()` returns the list
---     of trees. Otherwise, it returns `nil`.
--- @return table<integer, TSTree>?
function LanguageTree:parse(range, on_parse)
  if on_parse then
    return self:_async_parse(range, on_parse)
  end
  cancel_rvim_bg_jobs(self)
  local trees, _ = self:_parse(range, {})
  return trees
end

--- @param known table<string, table<string, TSTree>>
--- @param tree vim.treesitter.LanguageTree
local function add_known_trees(known, tree)
  for lang, child in pairs(tree._children) do
    local trees = known[lang] or {}
    known[lang] = trees
    for i in pairs(child._valid_regions) do
      local region = child._regions and child._regions[i]
      if region and child._trees[i] then
        trees[region_key(region)] = child._trees[i]
      end
    end
    add_known_trees(known, child)
  end
end

--- Parses the embedded languages around the screen, without a trace in this tree: a parse of nvim has the
--- children of the lines that were asked for and no others. The workers do the parses, and a later parse of
--- the same regions takes their trees.
---
--- @package
--- @param range Range
--- @param on_ready fun(ahead: vim.treesitter.LanguageTree) Not called when the text changes before.
function LanguageTree:_look_ahead(range, on_ready)
  local source, root = self._source, self._trees[1]
  if type(source) ~= 'number' or self._parent or self._logger or not root then
    return
  end
  if not self._valid_regions[1] then
    return -- the text was edited since: the parse of a redraw comes first
  end
  if not self._injection_query or #self._injection_query.captures == 0 then
    return on_ready(self)
  end
  local ahead = self._rvim_ahead
  if not ahead or ahead._trees[1] ~= root then
    cancel_rvim_ahead(self)
    ahead = LanguageTree.new(source, self._lang, self._opts)
    ahead._rvim_is_ahead = true
    ahead._injection_query = self._injection_query
    ahead._trees, ahead._valid_regions = { root }, { true }
    ahead._num_valid_regions, ahead._is_entirely_valid = 1, true
    self._rvim_ahead = ahead
  end
  ahead._rvim_known = {}
  add_known_trees(ahead._rvim_known, self)
  local function set_known(tree)
    tree._rvim_known = ahead._rvim_known
    for _, child in pairs(tree._children) do
      set_known(child)
    end
  end
  set_known(ahead)
  ahead:parse({ range }, function(err)
    if not err and self._rvim_ahead == ahead and self._trees[1] == root then
      on_ready(ahead)
    end
  end)
end

---@param thread_state ParserThreadState
---@param time integer
function LanguageTree:_subtract_time(thread_state, time)
  thread_state.timeout = thread_state.timeout and math.max(thread_state.timeout - time, 0)
  if thread_state.timeout == 0 then
    coroutine.yield(self._trees, false)
  end
end

--- @private
--- @param range? boolean|Range|Range[]
--- @param thread_state ParserThreadState
--- @return table<integer, TSTree> trees
--- @return boolean finished
function LanguageTree:_parse(range, thread_state)
  -- The rest of that change came without another `on_bytes`.
  local inside_tick = self._rvim_inside_tick
  if inside_tick and inside_tick ~= vim.api.nvim_buf_get_changedtick(self._source) then
    self:invalidate(true)
    self._rvim_inside_tick = inside_tick -- this can be inside of the change too
  end

  if self:is_valid(nil, type(range) == 'table' and range or nil) then
    self:_log('valid')
    return self._trees, true
  end

  local changes --- @type Range6[]?

  -- Collect some stats
  local no_regions_parsed = 0
  local query_time = 0
  local total_parse_time = 0

  while true do
    -- At least 1 region is invalid
    if not self:is_valid(true, type(range) == 'table' and range or nil) then
      changes, no_regions_parsed, total_parse_time = self:_parse_regions(range, thread_state)
    end

    if
      not range
      or (
        self._processed_injection_region
        and contains_region(
          self._processed_injection_region,
          range ~= true and range or entire_document_range
        )
      )
    then
      break
    end

    -- `nil` if a tree was replaced while the query ran: its regions are those of an old tree.
    local injections_by_lang = self:_get_injections(range, thread_state)
    if injections_by_lang then
      local time = tcall(self._add_injections, self, injections_by_lang)
      self:_subtract_time(thread_state, time)
      break
    end
  end

  self:_log({
    changes = changes and #changes > 0 and changes or nil,
    regions_parsed = no_regions_parsed,
    parse_time = total_parse_time,
    query_time = query_time,
    range = range,
  })

  self:_parse_children_ahead(range, thread_state)

  -- A child can be removed, added or replaced by another parse while this one waits.
  local parsed = {} ---@type table<string, vim.treesitter.LanguageTree>
  local again ---@type boolean
  repeat
    again = false
    for lang, child in pairs(self._children) do
      if parsed[lang] ~= child then
        parsed[lang] = child
        child:_parse(range, thread_state)
        again = true
        break
      end
    end
  until not again

  return self._trees, true
end

--- Invokes the callback for each |LanguageTree| recursively.
---
--- Note: This includes the invoking tree's child trees as well.
---
---@param fn fun(tree: TSTree, ltree: vim.treesitter.LanguageTree)
function LanguageTree:for_each_tree(fn)
  for _, tree in pairs(self._trees) do
    fn(tree, self)
  end

  for _, child in pairs(self._children) do
    child:for_each_tree(fn)
  end
end

--- Adds a child language to this |LanguageTree|.
---
--- If the language already exists as a child, it will first be removed.
---
---@private
---@param lang string Language to add.
---@return vim.treesitter.LanguageTree injected
function LanguageTree:add_child(lang)
  if self._children[lang] then
    self:remove_child(lang)
  end

  local child = LanguageTree.new(self._source, lang, self._opts)
  child._rvim_is_ahead, child._rvim_known = self._rvim_is_ahead, self._rvim_known

  -- Inherit recursive callbacks
  for nm, cb in pairs(self._callbacks_rec) do
    vim.list_extend(child._callbacks_rec[nm], cb)
  end

  child._parent = self
  self._children[lang] = child
  self:_do_callback('child_added', self._children[lang])

  return self._children[lang]
end

---Returns the parent tree. `nil` for the root tree.
---@return vim.treesitter.LanguageTree?
function LanguageTree:parent()
  return self._parent
end

--- Removes a child language from this |LanguageTree|.
---
---@private
---@param lang string Language to remove.
function LanguageTree:remove_child(lang)
  local child = self._children[lang]

  if child then
    self._children[lang] = nil
    child:destroy()
    self:_do_callback('child_removed', child)
  end
end

--- Destroys this |LanguageTree| and all its children.
---
--- Any cleanup logic should be performed here.
---
--- Note: This DOES NOT remove this tree from a parent. Instead,
--- `remove_child` must be called on the parent to remove it.
function LanguageTree:destroy()
  -- Cleanup here
  -- (a parse that waits for one of these jobs still has to finish the rest and run its callbacks)
  cancel_rvim_bg_jobs(self)
  cancel_rvim_ahead(self)
  for _, child in pairs(self._children) do
    child:destroy()
  end
end

---@param region Range6[]
local function region_tostr(region)
  if #region == 0 then
    return '[]'
  end
  local srow, scol = region[1][1], region[1][2]
  local erow, ecol = region[#region][4], region[#region][5]
  return string.format('[%d:%d-%d:%d]', srow, scol, erow, ecol)
end

---@private
---Iterate through all the regions. fn returns a boolean to indicate if the
---region is valid or not.
---@param fn fun(index: integer, region: Range6[]): boolean
function LanguageTree:_iter_regions(fn)
  if vim.deep_equal(self._valid_regions, {}) then
    return
  end

  if self._is_entirely_valid then
    self:_log('was valid')
  end

  local all_valid = true

  for i, region in pairs(self:included_regions()) do
    if self._valid_regions[i] then
      -- Setting this to nil rather than false allows us to determine if all regions were parsed
      -- just by checking the length of _valid_regions.
      self._valid_regions[i] = fn(i, region) and true or nil
      if not self._valid_regions[i] then
        self._num_valid_regions = self._num_valid_regions - 1
        self:_log(function()
          return 'invalidating region', i, region_tostr(region)
        end)
      end
    end

    if not self._valid_regions[i] then
      all_valid = false
    end
  end

  self._is_entirely_valid = all_valid
end

--- Sets the included regions that should be parsed by this |LanguageTree|.
--- A region is a set of nodes and/or ranges that will be parsed in the same context.
---
--- For example, `{ { node1 }, { node2} }` contains two separate regions.
--- They will be parsed by the parser in two different contexts, thus resulting
--- in two separate trees.
---
--- On the other hand, `{ { node1, node2 } }` is a single region consisting of
--- two nodes. This will be parsed by the parser in a single context, thus resulting
--- in a single tree.
---
--- This allows for embedded languages to be parsed together across different
--- nodes, which is useful for templating languages like ERB and EJS.
---
---@private
---@param new_regions (Range4|Range6|TSNode)[][] List of regions this tree should manage and parse.
function LanguageTree:set_included_regions(new_regions)
  -- Transform the tables from 4 element long to 6 element long (with byte offset)
  for _, region in ipairs(new_regions) do
    for i, range in ipairs(region) do
      if type(range) == 'table' and #range == 4 then
        region[i] = Range.add_bytes(self._source, range --[[@as Range4]])
      elseif type(range) == 'userdata' then
        --- @diagnostic disable-next-line: missing-fields LuaLS varargs bug
        region[i] = { range:range(true) }
      end
    end
  end

  -- included_regions is not guaranteed to be list-like, but this is still sound, i.e. if
  -- new_regions is different from included_regions, then outdated regions in included_regions are
  -- invalidated. For example, if included_regions = new_regions ++ hole ++ outdated_regions, then
  -- outdated_regions is invalidated by _iter_regions in else branch.
  if #self:included_regions() ~= #new_regions then
    -- TODO(lewis6991): inefficient; invalidate trees incrementally
    for _, t in pairs(self._trees) do
      self:_do_callback('changedtree', t:included_ranges(true), t)
    end
    self._trees = {}
    self:invalidate()
  else
    self:_iter_regions(function(i, region)
      return vim.deep_equal(new_regions[i], region)
    end)
  end

  self._regions = new_regions
  self._num_regions = #new_regions
  self:_regions_changed()
end

---Gets the set of included regions managed by this LanguageTree. This can be different from the
---regions set by injection query, because a partial |LanguageTree:parse()| drops the regions
---outside the requested range.
---Each list represents a range in the form of
---{ {start_row}, {start_col}, {start_bytes}, {end_row}, {end_col}, {end_bytes} }.
---@return table<integer, Range6[]>
function LanguageTree:included_regions()
  if self._regions then
    return self._regions
  end

  -- treesitter.c will default empty ranges to { -1, -1, -1, -1, -1, -1} (the full range)
  return { {} }
end

---@param node TSNode
---@param source string|integer
---@param metadata vim.treesitter.query.TSMetadata
---@param include_children boolean
---@return Range6[]
local function get_node_ranges(node, source, metadata, include_children)
  local range = vim.treesitter.get_range(node, source, metadata)
  local child_count = node:named_child_count()

  if include_children or child_count == 0 then
    return { range }
  end

  local ranges = {} ---@type Range6[]

  local srow, scol, sbyte, erow, ecol, ebyte = Range.unpack6(range)

  -- We are excluding children so we need to mask out their ranges
  for i = 0, child_count - 1 do
    local child = assert(node:named_child(i))
    local c_srow, c_scol, c_sbyte, c_erow, c_ecol, c_ebyte = child:range(true)
    if c_srow > srow or c_scol > scol then
      ranges[#ranges + 1] = { srow, scol, sbyte, c_srow, c_scol, c_sbyte }
    end
    srow = c_erow
    scol = c_ecol
    sbyte = c_ebyte
  end

  if erow > srow or ecol > scol then
    ranges[#ranges + 1] = Range.add_bytes(source, { srow, scol, sbyte, erow, ecol, ebyte })
  end

  return ranges
end

---Finds the intersection between two regions, assuming they are sorted in ascending order by
---starting point.
---@param region1 Range6[]
---@param region2 Range6[]? No ranges mean the whole buffer.
---@return Range6[]
local function clip_regions(region1, region2)
  if not region2 or #region2 == 0 then
    return region1
  end

  local result = {}
  local i, j = 1, 1

  while i <= #region1 and j <= #region2 do
    local r1 = region1[i]
    local r2 = region2[j]

    local intersection = Range.intersection(r1, r2)
    if intersection then
      table.insert(result, intersection)
    end

    -- Advance the range that ends earlier
    if Range.cmp_pos.le(r1[4], r1[5], r2[4], r2[5]) then
      i = i + 1
    else
      j = j + 1
    end
  end

  return result
end

---@nodoc
---@class vim.treesitter.languagetree.InjectionElem
---@field combined boolean
---@field regions Range6[][]

---@alias vim.treesitter.languagetree.Injection table<string,table<integer,vim.treesitter.languagetree.InjectionElem>>

---@param t vim.treesitter.languagetree.Injection
---@param pattern integer
---@param lang string
---@param combined boolean
---@param ranges Range6[]
---@param parent_ranges Range6[]?
---@param result table<string,Range6[][]>
local function add_injection(t, pattern, lang, combined, ranges, parent_ranges, result)
  -- A tree that is not parsed again yet can have its nodes outside of its new region.
  ranges = clip_regions(ranges, parent_ranges)
  if #ranges == 0 then
    -- Make sure not to add an empty range set as this is interpreted to mean the whole buffer.
    return
  end

  if not result[lang] then
    result[lang] = {}
  end

  if not combined then
    table.insert(result[lang], ranges)
    return
  end

  if not t[lang] then
    t[lang] = {}
  end

  -- Key this by pattern. For combined injections, all captures of this pattern
  -- will be parsed by treesitter as the same "source".
  if not t[lang][pattern] then
    local regions = {}
    t[lang][pattern] = regions
    table.insert(result[lang], regions)
  end

  for _, range in ipairs(ranges) do
    table.insert(t[lang][pattern], range)
  end
end

-- TODO(clason): replace by refactored `ts.has_parser` API (without side effects)
--- The result of this function is cached to prevent nvim_get_runtime_file from being
--- called too often
--- @param lang string parser name
--- @return boolean # true if parser for {lang} exists on rtp
local has_parser = vim.func._memoize(1, function(lang)
  return vim._ts_has_language(lang)
    or #vim.api.nvim_get_runtime_file('parser/' .. lang .. '.*', false) > 0
end)

--- Return parser name for language (if exists) or filetype (if registered and exists).
---
---@param alias string language or filetype name
---@return string? # resolved parser name
local function resolve_lang(alias)
  -- normalize: treesitter language names are always lower case and use underscores
  -- Language name (from `get_text_node`) may end with "\n".
  alias = alias and alias:gsub('%s+', ''):lower():gsub('%-', '_')

  -- validate that `alias` is a legal language
  if not (alias and alias:match('[%w_]+') == alias) then
    return
  end

  if has_parser(alias) then
    return alias
  end

  local lang = vim.treesitter.language.get_lang(alias)
  if lang and has_parser(lang) then
    return lang
  end
end

---@private
--- Extract injections according to:
--- https://tree-sitter.github.io/tree-sitter/3-syntax-highlighting.html#language-injection
---@param match table<integer,TSNode[]>
---@param metadata vim.treesitter.query.TSMetadata
---@return string?, boolean, Range6[]
function LanguageTree:_get_injection(match, metadata)
  local ranges = {} ---@type Range6[]
  local combined = metadata['injection.combined'] ~= nil
  local injection_lang = metadata['injection.language'] --[[@as string?]]
  local lang = metadata['injection.self'] ~= nil and self:lang()
    or metadata['injection.parent'] ~= nil and self._parent:lang()
    or (injection_lang and resolve_lang(injection_lang))
  local include_children = metadata['injection.include-children'] ~= nil

  for id, nodes in pairs(match) do
    for _, node in ipairs(nodes) do
      local name = self._injection_query.captures[id]
      -- Lang should override any other language tag
      if name == 'injection.language' then
        local text = vim.treesitter.get_node_text(node, self._source, { metadata = metadata[id] })
        lang = resolve_lang(text)
      elseif name == 'injection.filename' then
        local text = vim.treesitter.get_node_text(node, self._source, { metadata = metadata[id] })
        local ft = vim.filetype.match({ filename = text })
        lang = ft and resolve_lang(ft)
      elseif name == 'injection.content' then
        for _, range in ipairs(get_node_ranges(node, self._source, metadata[id], include_children)) do
          ranges[#ranges + 1] = range
        end
      end
    end
  end

  return lang, combined, ranges
end

local orig_get_injection = LanguageTree._get_injection

local function get_rust_inj_plan(inj_query)
  local plan = inj_query._rust_inj_plan
  if plan ~= nil then
    return plan or nil
  end
  if not rvim_compile_inj_plan then
    inj_query._rust_inj_plan = false
    return nil
  end
  plan = rvim_compile_inj_plan(inj_query.query)
  inj_query._rust_inj_plan = plan or false
  return plan
end

--- Gets language injection regions by language.
---
--- This is where most of the injection processing occurs.
---
--- TODO: Allow for an offset predicate to tailor the injection range
---       instead of using the entire nodes range.
--- @private
--- @param range Range|Range[]|true
--- @param thread_state ParserThreadState
--- @return table<string, Range6[][]>? injections `nil` if the trees changed while this yielded
function LanguageTree:_get_injections(range, thread_state)
  if not self._injection_query or #self._injection_query.captures == 0 then
    self._processed_injection_region = entire_document_range
    return {}
  end

  local start = hrtime()
  local tree_gen = self._rvim_tree_gen

  ---@type table<string,Range6[][]>
  local result = {}

  local full_scan = range == true or self._injection_query.has_combined_injections
  if not full_scan and type(range[1]) ~= 'table' then
    ---@diagnostic disable-next-line: missing-fields, assign-type-mismatch
    range = { range }
  end
  ---@cast range Range[]

  local inj_query = self._injection_query
  local rust_plan = rvim_match_injections ~= nil
    and type(self._source) == 'number'
    and not query._builtin_overridden
    and inj_query.iter_matches == query._orig_iter_matches
    and self._get_injection == orig_get_injection
    and get_rust_inj_plan(inj_query)
  if self._rvim_is_ahead and not rust_plan then
    self._processed_injection_region = entire_document_range
    return {} -- nvim does not ask for these regions, so no Lua of others may hear of them
  end
  local rust_buf = rust_plan
    and (self._source == 0 and vim.api.nvim_get_current_buf() or self._source)

  for tree_index, tree in pairs(self._trees) do
    ---@type vim.treesitter.languagetree.Injection
    local injections = {}
    local root_node = tree:root()
    local parent_ranges = self._regions and self._regions[tree_index] or nil
    local scan_region ---@type Range4[]
    if full_scan then
      --- @diagnostic disable-next-line: missing-fields LuaLS varargs bug
      scan_region = { { root_node:range() } }
    else
      scan_region = range
    end

    for _, r in ipairs(scan_region) do
      local start_line, _, end_line, _ = Range.unpack4(r)
      local handled = false
      if rust_plan then
        local matches = self:_scan_in_background(
          tree,
          rust_plan,
          start_line,
          end_line + 1,
          thread_state
        )
        if self._rvim_tree_gen ~= tree_gen then
          return
        end
        local ok = matches ~= nil
        if not ok then
          ok, matches = rvim_match_injections(
            rust_buf,
            tree,
            inj_query.query,
            rust_plan,
            start_line,
            end_line + 1,
            self._parent ~= nil
          )
        end
        if ok then
          handled = true
          if matches then
            for i = 1, #matches do
              local m = matches[i]
              local pattern, lang_kind, lang_str, combined, ranges = m[1], m[2], m[3], m[4], m[5]
              local lang ---@type string?
              if lang_kind == 0 then
                lang = lang_str and resolve_lang(lang_str)
              elseif lang_kind == 1 then
                lang = self:lang()
              elseif lang_kind == 2 then
                lang = self._parent:lang()
              elseif lang_kind == 3 then
                local ft = lang_str and vim.filetype.match({ filename = lang_str })
                lang = ft and resolve_lang(ft)
              end
              if lang then
                add_injection(injections, pattern, lang, combined, ranges, parent_ranges, result)
              else
                self:_log('match from injection query failed for pattern', pattern)
              end
            end
          end
          local current_time = hrtime()
          self:_subtract_time(thread_state, current_time - start)
          start = hrtime()
        end
      end
      if not handled and not self._rvim_is_ahead then
        for pattern, match, metadata in
          inj_query:iter_matches(root_node, self._source, start_line, end_line + 1)
        do
          local lang, combined, ranges = self:_get_injection(match, metadata)
          if lang then
            add_injection(injections, pattern, lang, combined, ranges, parent_ranges, result)
          else
            self:_log('match from injection query failed for pattern', pattern)
          end

          -- Check the current function duration against the timeout, if it exists.
          local current_time = hrtime()
          self:_subtract_time(thread_state, current_time - start)
          start = hrtime()
        end
      end
    end
  end

  if self._rvim_tree_gen ~= tree_gen then
    return
  end
  if full_scan then
    self._processed_injection_region = entire_document_range
  else
    self._processed_injection_region = range
  end

  return result
end

---@private
---@param cb_name TSCallbackName
function LanguageTree:_do_callback(cb_name, ...)
  for _, cb in ipairs(self._callbacks[cb_name]) do
    cb(...)
  end
  for _, cb in ipairs(self._callbacks_rec[cb_name]) do
    cb(...)
  end
end

---@package
function LanguageTree:_edit(
  start_byte,
  end_byte_old,
  end_byte_new,
  start_row,
  start_col,
  end_row_old,
  end_col_old,
  end_row_new,
  end_col_new
)
  for i, tree in pairs(self._trees) do
    self._trees[i] = tree:edit(
      start_byte,
      end_byte_old,
      end_byte_new,
      start_row,
      start_col,
      end_row_old,
      end_col_old,
      end_row_new,
      end_col_new
    )
  end

  self:_regions_changed()

  if self._regions then
    local regions = {} ---@type table<integer, Range6[]>
    local num_regions = 0
    for i, tree in pairs(self._trees) do
      regions[i] = tree:included_ranges(true)
      num_regions = num_regions + 1
    end
    -- Regions that were not parsed yet are lost here; only the parent can find them again.
    if num_regions ~= self._num_regions and self._parent then
      self._parent._processed_injection_region = nil
    end
    self._regions = regions
    self._num_regions = num_regions
  end

  local changed_range = {
    start_row,
    start_col,
    start_byte,
    end_row_old,
    end_col_old,
    end_byte_old,
  }

  -- Validate regions after editing the tree
  self:_iter_regions(function(_, region)
    if #region == 0 then
      -- empty region, use the full source
      return false
    end
    for _, r in ipairs(region) do
      if Range.intercepts(r, changed_range) then
        return false
      end
    end
    return true
  end)

  for _, child in pairs(self._children) do
    child:_edit(
      start_byte,
      end_byte_old,
      end_byte_new,
      start_row,
      start_col,
      end_row_old,
      end_col_old,
      end_row_new,
      end_col_new
    )
  end
end

---@param buf integer
---@param changed_tick integer
---@param start_row integer
---@param start_col integer
---@param start_byte integer
---@param old_row integer
---@param old_col integer
---@param old_byte integer
---@param new_row integer
---@param new_col integer
---@param new_byte integer
function LanguageTree:_on_bytes(
  buf,
  changed_tick,
  start_row,
  start_col,
  start_byte,
  old_row,
  old_col,
  old_byte,
  new_row,
  new_col,
  new_byte
)
  local old_end_col = old_col + ((old_row == 0) and start_col or 0)
  local new_end_col = new_col + ((new_row == 0) and start_col or 0)

  self:_log(
    'on_bytes',
    buf,
    changed_tick,
    start_row,
    start_col,
    start_byte,
    old_row,
    old_col,
    old_byte,
    new_row,
    new_col,
    new_byte
  )

  self:_tell_changes() -- the lines are still those of the changes
  if old_row >= 64 or new_row >= 64 then
    self._rvim_large_edit = true
  end
  cancel_rvim_bg_jobs(self)
  cancel_rvim_ahead(self)
  local inside_tick = self._rvim_inside_tick
  if inside_tick then
    self:invalidate(true) -- the text of the tree can have this change already
    self._rvim_inside_tick = inside_tick -- and the next one too
  end

  local deleted_byte = old_byte
  local tree = self._trees[1]
  if rvim and tree and old_row > 0 and start_col + old_col + new_col == 0 then
    deleted_byte = rvim.ts_deleted_bytes(tree, buf, old_row, new_row, old_byte, new_byte)
  end

  -- Edit trees together BEFORE emitting a bytes callback.
  self:_edit(
    start_byte,
    start_byte + deleted_byte,
    start_byte + new_byte,
    start_row,
    start_col,
    start_row + old_row,
    old_end_col,
    start_row + new_row,
    new_end_col
  )

  self:_do_callback(
    'bytes',
    buf,
    changed_tick,
    start_row,
    start_col,
    start_byte,
    old_row,
    old_col,
    old_byte,
    new_row,
    new_col,
    new_byte
  )
end

function LanguageTree:_on_reload()
  self:invalidate(true)
end

function LanguageTree:_on_detach(...)
  self:invalidate(true)
  if rvim and rvim.ts_regions_forget and type(self._source) == 'number' then
    rvim.ts_regions_forget(self._source)
  end
  self:_do_callback('detach', ...)
  if self._logfile then
    self._logger('nvim', 'detaching')
    self._logger = nil
    self._logfile:close()
  end
end

--- Registers callbacks for the [LanguageTree].
---@param cbs table<TSCallbackNameOn,function> An [nvim_buf_attach()]-like table argument with the following handlers:
---           - `on_bytes` : see [nvim_buf_attach()].
---           - `on_changedtree` : a callback that will be called every time the tree has syntactical changes.
---              It will be passed two arguments: a table of the ranges (as node ranges) that
---              changed and the changed tree.
---           - `on_child_added` : emitted when a child is added to the tree.
---           - `on_child_removed` : emitted when a child is removed from the tree.
---           - `on_detach` : emitted when the buffer is detached, see [nvim_buf_detach_event].
---              Takes one argument, the number of the buffer.
--- @param recursive? boolean Apply callbacks recursively for all children. Any new children will
---                           also inherit the callbacks.
function LanguageTree:register_cbs(cbs, recursive)
  if not cbs then
    return
  end

  local callbacks = recursive and self._callbacks_rec or self._callbacks

  for name, cbname in pairs(TSCallbackNames) do
    if cbs[name] then
      table.insert(callbacks[cbname], cbs[name])
    end
  end

  if recursive then
    for _, child in pairs(self._children) do
      child:register_cbs(cbs, true)
    end
  end
end

---@param tree TSTree
---@param range Range
---@return boolean
local function tree_contains(tree, range)
  local tree_ranges = tree:included_ranges(false)

  for _, tree_range in ipairs(tree_ranges) do
    if Range.contains(tree_range, range) then
      return true
    end
  end

  return false
end

--- Determines whether {range} is contained in the |LanguageTree|.
---
---@param range Range4
---@return boolean
function LanguageTree:contains(range)
  for _, tree in pairs(self._trees) do
    if tree_contains(tree, range) then
      return true
    end
  end

  return false
end

--- @class vim.treesitter.LanguageTree.tree_for_range.Opts
--- @inlinedoc
---
--- Ignore injected languages
--- (default: `true`)
--- @field ignore_injections? boolean

--- Gets the tree that contains {range}.
---
---@param range Range4
---@param opts? vim.treesitter.LanguageTree.tree_for_range.Opts
---@return TSTree?
function LanguageTree:tree_for_range(range, opts)
  opts = opts or {}
  local ignore = vim.F.if_nil(opts.ignore_injections, true)

  if not ignore then
    for _, child in pairs(self._children) do
      local tree = child:tree_for_range(range, opts)
      if tree then
        return tree
      end
    end
  end

  for _, tree in pairs(self._trees) do
    if tree_contains(tree, range) then
      return tree
    end
  end

  return nil
end

--- Gets the smallest node that contains {range}.
---
---@param range Range4
---@param opts? vim.treesitter.LanguageTree.tree_for_range.Opts
---@return TSNode?
function LanguageTree:node_for_range(range, opts)
  local tree = self:tree_for_range(range, opts)
  if tree then
    return tree:root():descendant_for_range(unpack(range))
  end
end

--- Gets the smallest named node that contains {range}.
---
---@param range Range4
---@param opts? vim.treesitter.LanguageTree.tree_for_range.Opts
---@return TSNode?
function LanguageTree:named_node_for_range(range, opts)
  local tree = self:tree_for_range(range, opts)
  if tree then
    return tree:root():named_descendant_for_range(unpack(range))
  end
end

--- Gets the appropriate language that contains {range}.
---
---@param range Range4
---@return vim.treesitter.LanguageTree tree Managing {range}
function LanguageTree:language_for_range(range)
  for _, child in pairs(self._children) do
    if child:contains(range) then
      return child:language_for_range(range)
    end
  end

  return self
end

return LanguageTree
