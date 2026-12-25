local api, if_nil = vim.api, vim.F.if_nil
local orig_exec_autocmds = api.nvim_exec_autocmds
local orig_get_autocmds = api.nvim_get_autocmds
local orig_set_extmark = api.nvim_buf_set_extmark
local orig_get_lines = api.nvim_buf_get_lines
local orig_hl_range = rawget(vim, 'hl') and vim.hl.range or nil
--- Whether vim.hl.range() is nvim's own. Does not load vim.hl: that creates a namespace, and in nvim
--- the first diagnostic to be shown does it.
local function is_orig_hl_range()
  local hl = rawget(vim, 'hl')
  if hl and not orig_hl_range and type(hl.range) == 'function' then
    if vim.endswith(debug.getinfo(hl.range, 'S').source, 'vim/hl.lua') then
      orig_hl_range = hl.range
    end
  end
  return hl == nil or hl.range == orig_hl_range
end
local rvim_diag = vim.rvim and vim.rvim.diag_set and vim.rvim or nil
local ok_tnew, table_new = pcall(require, 'table.new')
if not ok_tnew then
  table_new = function()
    return {}
  end
end

local M = {}

--- @param title string
--- @return integer?
local function get_qf_id_for_title(title)
  local lastqflist = vim.fn.getqflist({ nr = '$' })
  for i = 1, lastqflist.nr do
    local qflist = vim.fn.getqflist({ nr = i, id = 0, title = 0 })
    if qflist.title == title then
      return qflist.id
    end
  end

  return nil
end

--- Diagnostics use the same indexing as the rest of the Nvim API (i.e. 0-based
--- rows and columns). |api-indexing|
--- @class vim.Diagnostic.Set
---
--- The starting line of the diagnostic (0-indexed)
--- @field lnum integer
---
--- The starting column of the diagnostic (0-indexed)
--- (default: `0`)
--- @field col? integer
---
--- The final line of the diagnostic (0-indexed)
--- (default: `lnum`)
--- @field end_lnum? integer
---
--- The final column of the diagnostic (0-indexed)
--- (default: `col`)
--- @field end_col? integer
---
--- The severity of the diagnostic |vim.diagnostic.severity|
--- (default: `vim.diagnostic.severity.ERROR`)
--- @field severity? vim.diagnostic.Severity
---
--- The diagnostic text
--- @field message string
---
--- The source of the diagnostic
--- @field source? string
---
--- The diagnostic code
--- @field code? string|integer
---
--- @field _tags? { deprecated: boolean, unnecessary: boolean}
---
--- Arbitrary data plugins or users can add
--- @field user_data? any arbitrary data plugins can add

--- [diagnostic-structure]()
---
--- Diagnostics use the same indexing as the rest of the Nvim API (i.e. 0-based
--- rows and columns). |api-indexing|
--- @class vim.Diagnostic : vim.Diagnostic.Set
--- @field bufnr integer Buffer number
--- @field end_lnum integer The final line of the diagnostic (0-indexed)
--- @field col integer The starting column of the diagnostic (0-indexed)
--- @field end_col integer The final column of the diagnostic (0-indexed)
--- @field severity vim.diagnostic.Severity The severity of the diagnostic |vim.diagnostic.severity|
--- @field namespace? integer
--- @field _extmark_id? integer

--- Many of the configuration options below accept one of the following:
--- - `false`: Disable this feature
--- - `true`: Enable this feature, use default settings.
--- - `table`: Enable this feature with overrides. Use an empty table to use default values.
--- - `function`: Function with signature (namespace, bufnr) that returns any of the above.
--- @class vim.diagnostic.Opts
---
--- Used to call attention to a diagnostic ("underline" is a misnomer).
--- Controls the |hl-DiagnosticUnnecessary| and |hl-DiagnosticDeprecated| highlights.
--- (default: `true`)
--- @field underline? boolean|vim.diagnostic.Opts.Underline|fun(namespace: integer, bufnr:integer): vim.diagnostic.Opts.Underline
---
--- Use virtual text for diagnostics. If multiple diagnostics are set for a
--- namespace, one prefix per diagnostic + the last diagnostic message are
--- shown.
--- (default: `false`)
--- @field virtual_text? boolean|vim.diagnostic.Opts.VirtualText|fun(namespace: integer, bufnr:integer): vim.diagnostic.Opts.VirtualText
---
--- Use virtual lines for diagnostics.
--- (default: `false`)
--- @field virtual_lines? boolean|vim.diagnostic.Opts.VirtualLines|fun(namespace: integer, bufnr:integer): vim.diagnostic.Opts.VirtualLines
---
--- Use signs for diagnostics |diagnostic-signs|.
--- (default: `true`)
--- @field signs? boolean|vim.diagnostic.Opts.Signs|fun(namespace: integer, bufnr:integer): vim.diagnostic.Opts.Signs
---
--- Options for floating windows. See |vim.diagnostic.Opts.Float|.
--- @field float? boolean|vim.diagnostic.Opts.Float|fun(namespace?: integer|integer[], bufnr:integer): vim.diagnostic.Opts.Float
---
--- Options for the statusline component.
--- @field status? vim.diagnostic.Opts.Status
---
--- Update diagnostics in Insert mode
--- (if `false`, diagnostics are updated on |InsertLeave|)
--- (default: `false`)
--- @field update_in_insert? boolean
---
--- Sort diagnostics by severity. This affects the order in which signs,
--- virtual text, and highlights are displayed. When true, higher severities are
--- displayed before lower severities (e.g. ERROR is displayed before WARN).
--- Options:
---   - {reverse}? (boolean) Reverse sort order
--- (default: `false`)
--- @field severity_sort? boolean|{reverse?:boolean}
---
--- Default values for |vim.diagnostic.jump()|. See |vim.diagnostic.Opts.Jump|.
--- @field jump? vim.diagnostic.Opts.Jump

--- @class (private) vim.diagnostic.OptsResolved
--- @field float vim.diagnostic.Opts.Float
--- @field update_in_insert boolean
--- @field underline vim.diagnostic.Opts.Underline
--- @field virtual_text vim.diagnostic.Opts.VirtualText
--- @field virtual_lines vim.diagnostic.Opts.VirtualLines
--- @field signs vim.diagnostic.Opts.Signs
--- @field severity_sort {reverse?:boolean}

--- @class vim.diagnostic.Opts.Float : vim.lsp.util.open_floating_preview.Opts
---
--- Buffer number to show diagnostics from.
--- (default: current buffer)
--- @field bufnr? integer
---
--- Limit diagnostics to the given namespace(s).
--- @field namespace? integer|integer[]
---
--- Show diagnostics from the whole buffer (`buffer`), the current cursor line
--- (`line`), or the current cursor position (`cursor`). Shorthand versions
--- are also accepted (`c` for `cursor`, `l` for `line`, `b` for `buffer`).
--- (default: `line`)
--- @field scope? 'line'|'buffer'|'cursor'|'c'|'l'|'b'
---
--- If {scope} is "line" or "cursor", use this position rather than the cursor
--- position. If a number, interpreted as a line number; otherwise, a
--- (row, col) tuple.
--- @field pos? integer|[integer,integer]
---
--- Sort diagnostics by severity.
--- Overrides the setting from |vim.diagnostic.config()|.
--- (default: `false`)
--- @field severity_sort? boolean|{reverse?:boolean}
---
--- See |diagnostic-severity|.
--- Overrides the setting from |vim.diagnostic.config()|.
--- @field severity? vim.diagnostic.SeverityFilter
---
--- String to use as the header for the floating window. If a table, it is
--- interpreted as a `[text, hl_group]` tuple.
--- Overrides the setting from |vim.diagnostic.config()|.
--- @field header? string|[string,any]
---
--- Include the diagnostic source in the message.
--- Use "if_many" to only show sources if there is more than one source of
--- diagnostics in the buffer. Otherwise, any truthy value means to always show
--- the diagnostic source.
--- Overrides the setting from |vim.diagnostic.config()|.
--- @field source? boolean|'if_many'
---
--- A function that takes a diagnostic as input and returns a string or nil.
--- If the return value is nil, the diagnostic is not displayed by the handler.
--- Else the output text is used to display the diagnostic.
--- Overrides the setting from |vim.diagnostic.config()|.
--- @field format? fun(diagnostic:vim.Diagnostic): string?
---
--- Prefix each diagnostic in the floating window:
--- - If a `function`, {i} is the index of the diagnostic being evaluated and
---   {total} is the total number of diagnostics displayed in the window. The
---   function should return a `string` which is prepended to each diagnostic
---   in the window as well as an (optional) highlight group which will be
---   used to highlight the prefix.
--- - If a `table`, it is interpreted as a `[text, hl_group]` tuple as
---   in |nvim_echo()|
--- - If a `string`, it is prepended to each diagnostic in the window with no
---   highlight.
--- Overrides the setting from |vim.diagnostic.config()|.
--- @field prefix? string|table|(fun(diagnostic:vim.Diagnostic,i:integer,total:integer): string, string)
---
--- Same as {prefix}, but appends the text to the diagnostic instead of
--- prepending it.
--- Overrides the setting from |vim.diagnostic.config()|.
--- @field suffix? string|table|(fun(diagnostic:vim.Diagnostic,i:integer,total:integer): string, string)

--- @class vim.diagnostic.Opts.Status
---
--- Function that accepts a mapping of |diagnostic-severity| to the number of diagnostics of the
--- corresponding severity (only those having at least 1 diagnostic) and returns a 'statusline'
--- component. Highlights must be applied by the `format` function.
--- Example:
--- ```lua
--- local signs = {
---   [vim.diagnostic.severity.ERROR] = "A",
---   -- ...
--- }
--- local hl_map = {
---   [vim.diagnostic.severity.ERROR] = 'DiagnosticSignError',
---   -- ...
--- }
--- vim.diagnostic.config({
---   status = {
---     format = function(severity_counts)
---       local items = {}
---       for severity in ipairs(vim.diagnostic.severity) do
---         local count = severity_counts[severity] or 0
---         table.insert(items, ("%%#%s#%s %s"):format(hl_map[severity], signs[severity], count))
---       end
---       return table.concat(items, " ")
---     end
---   }
--- })
--- ```
--- @field format? (fun(counts:table<vim.diagnostic.Severity,integer>): string)

--- @class vim.diagnostic.Opts.Underline
---
--- Only underline diagnostics matching the given
--- severity |diagnostic-severity|.
--- @field severity? vim.diagnostic.SeverityFilter

--- @class vim.diagnostic.Opts.VirtualText
---
--- Only show virtual text for diagnostics matching the given
--- severity |diagnostic-severity|
--- @field severity? vim.diagnostic.SeverityFilter
---
--- Show or hide diagnostics based on the current cursor line.  If `true`, only diagnostics on the
--- current cursor line are shown.  If `false`, all diagnostics are shown except on the current
--- cursor line.  If `nil`, all diagnostics are shown.
--- (default `nil`)
--- @field current_line? boolean
---
--- Include the diagnostic source in virtual text. Use `'if_many'` to only
--- show sources if there is more than one diagnostic source in the buffer.
--- Otherwise, any truthy value means to always show the diagnostic source.
--- @field source? boolean|"if_many"
---
--- Amount of empty spaces inserted at the beginning of the virtual text.
--- @field spacing? integer
---
--- Prepend diagnostic message with prefix. If a `function`, {i} is the index
--- of the diagnostic being evaluated, and {total} is the total number of
--- diagnostics for the line. This can be used to render diagnostic symbols
--- or error codes.
--- @field prefix? string|(fun(diagnostic:vim.Diagnostic,i:integer,total:integer): string)
---
--- Append diagnostic message with suffix.
--- This can be used to render an LSP diagnostic error code.
--- @field suffix? string|(fun(diagnostic:vim.Diagnostic): string)
---
--- If not nil, the return value is the text used to display the diagnostic. Example:
--- ```lua
--- function(diagnostic)
---   if diagnostic.severity == vim.diagnostic.severity.ERROR then
---     return string.format("E: %s", diagnostic.message)
---   end
---   return diagnostic.message
--- end
--- ```
--- If the return value is nil, the diagnostic is not displayed by the handler.
--- @field format? fun(diagnostic:vim.Diagnostic): string?
---
--- See |nvim_buf_set_extmark()|.
--- @field hl_mode? 'replace'|'combine'|'blend'
---
--- See |nvim_buf_set_extmark()|.
--- @field virt_text? [string,any][]
---
--- See |nvim_buf_set_extmark()|.
--- @field virt_text_pos? 'eol'|'eol_right_align'|'inline'|'overlay'|'right_align'
---
--- See |nvim_buf_set_extmark()|.
--- @field virt_text_win_col? integer
---
--- See |nvim_buf_set_extmark()|.
--- @field virt_text_hide? boolean

--- @class vim.diagnostic.Opts.VirtualLines
---
--- Only show virtual lines for diagnostics matching the given
--- severity |diagnostic-severity|
--- @field severity? vim.diagnostic.SeverityFilter
---
--- Only show diagnostics for the current line.
--- (default: `false`)
--- @field current_line? boolean
---
--- A function that takes a diagnostic as input and returns a string or nil.
--- If the return value is nil, the diagnostic is not displayed by the handler.
--- Else the output text is used to display the diagnostic.
--- @field format? fun(diagnostic:vim.Diagnostic): string?

--- @class vim.diagnostic.Opts.Signs
---
--- Only show signs for diagnostics matching the given
--- severity |diagnostic-severity|
--- @field severity? vim.diagnostic.SeverityFilter
---
--- Base priority to use for signs. When {severity_sort} is used, the priority
--- of a sign is adjusted based on its severity.
--- Otherwise, all signs use the same priority.
--- (default: `10`)
--- @field priority? integer
---
--- A table mapping |diagnostic-severity| to the sign text to display in the
--- sign column and statusline. The default is to use `"E"`, `"W"`, `"I"`, and `"H"`
--- for errors, warnings, information, and hints, respectively. Example:
--- ```lua
--- vim.diagnostic.config({
---   signs = { text = { [vim.diagnostic.severity.ERROR] = 'E', ... } }
--- })
--- ```
--- @field text? table<vim.diagnostic.Severity,string>
---
--- A table mapping |diagnostic-severity| to the highlight group used for the
--- line number where the sign is placed.
--- @field numhl? table<vim.diagnostic.Severity,string>
---
--- A table mapping |diagnostic-severity| to the highlight group used for the
--- whole line the sign is placed in.
--- @field linehl? table<vim.diagnostic.Severity,string>

--- @class vim.diagnostic.Opts.Jump
---
--- Default value of the {on_jump} parameter of |vim.diagnostic.jump()|.
--- @field on_jump? fun(diagnostic:vim.Diagnostic?, bufnr:integer)
---
--- Default value of the {wrap} parameter of |vim.diagnostic.jump()|.
--- (default: true)
--- @field wrap? boolean
---
--- Default value of the {severity} parameter of |vim.diagnostic.jump()|.
--- @field severity? vim.diagnostic.SeverityFilter
---
--- Default value of the {_highest} parameter of |vim.diagnostic.jump()|.
--- @field package _highest? boolean

-- TODO: inherit from `vim.diagnostic.Opts`, implement its fields.
--- Optional filters |kwargs|, or `nil` for all.
--- @class vim.diagnostic.Filter
--- @inlinedoc
---
--- Diagnostic namespace, or `nil` for all.
--- @field ns_id? integer
---
--- Buffer number, or 0 for current buffer, or `nil` for all buffers.
--- @field bufnr? integer

--- @nodoc
--- @enum vim.diagnostic.Severity
M.severity = {
  ERROR = 1,
  WARN = 2,
  INFO = 3,
  HINT = 4,
}

--- @enum vim.diagnostic.SeverityName
local severity_invert = {
  [1] = 'ERROR',
  [2] = 'WARN',
  [3] = 'INFO',
  [4] = 'HINT',
}

do
  --- Set extra fields through table alias to hide from analysis tools
  local s = M.severity --- @type table<any,any>

  for i, name in ipairs(severity_invert) do
    s[i] = name
  end

  --- Mappings from qflist/loclist error types to severities
  s.E = 1
  s.W = 2
  s.I = 3
  s.N = 4
end

--- See |diagnostic-severity| and |vim.diagnostic.get()|
--- @alias vim.diagnostic.SeverityFilter
--- | vim.diagnostic.Severity
--- | vim.diagnostic.Severity[]
--- | {min:vim.diagnostic.Severity,max:vim.diagnostic.Severity}

--- @type vim.diagnostic.Opts
local global_diagnostic_options = {
  signs = true,
  underline = true,
  virtual_text = false,
  virtual_lines = false,
  float = true,
  update_in_insert = false,
  severity_sort = false,
  jump = {
    -- Wrap around buffer
    wrap = true,
  },
}

--- @class (private) vim.diagnostic.Handler
--- @field show? fun(namespace: integer, bufnr: integer, diagnostics: vim.Diagnostic[], opts?: vim.diagnostic.OptsResolved)
--- @field hide? fun(namespace:integer, bufnr:integer)

--- @nodoc
--- @type table<string,vim.diagnostic.Handler>
M.handlers = setmetatable({}, {
  __newindex = function(t, name, handler)
    vim.validate('handler', handler, 'table')
    rawset(t, name, handler)
    if global_diagnostic_options[name] == nil then
      global_diagnostic_options[name] = true
    end
  end,
})

-- Metatable that automatically creates an empty table when assigning to a missing key
local bufnr_and_namespace_cacher_mt = {
  --- @param t table<integer,table>
  --- @param bufnr integer
  --- @return table
  __index = function(t, bufnr)
    assert(bufnr > 0, 'Invalid buffer number')
    t[bufnr] = {}
    return t[bufnr]
  end,
}

-- bufnr -> ns -> Diagnostic[]
local diagnostic_cache = {} --- @type table<integer,table<integer,vim.Diagnostic[]?>>
local diag_templates = {} --- @type table<integer,table<integer,table>>
--- The keys of nvim's `diagnostic_cache`, wherever the lists are: bufnr -> ns -> changedtick of the
--- buffer when the list was set. A buffer has an entry from the first look at its diagnostics on, also
--- without any: what works on all buffers (hide, reset, ...) goes through these entries, in the order
--- of `pairs()`. So this table is read and written exactly where nvim reads and writes its cache.
local diag_ns_keys = {} --- @type table<integer,table<integer,integer>>
--- The lists that were set while their buffer was not loaded, bufnr -> ns -> list. The handlers wait with
--- these diagnostics for the buffer to load, and must see the extmarks that they get then.
local diag_unloaded_lists = {} --- @type table<integer,table<integer,vim.Diagnostic[]>>
local diag_wipeout_group = api.nvim_create_augroup('nvim.diagnostic.buf_wipeout', {})
--- What nvim does to read `diagnostic_cache[bufnr]`: creates the entry of the buffer if it has none.
--- Creating the autocommand is what raises for a buffer that does not exist.
--- @param bufnr integer
--- @return table<integer,integer>
local function visit_buffer(bufnr)
  local keys = diag_ns_keys[bufnr]
  if not keys then
    assert(bufnr > 0, 'Invalid buffer number')
    api.nvim_create_autocmd('BufWipeout', {
      group = diag_wipeout_group,
      buf = bufnr,
      callback = function()
        diag_templates[bufnr] = nil
        diag_unloaded_lists[bufnr] = nil
        diag_ns_keys[bufnr] = nil
        if rvim_diag then
          rvim_diag.diag_clear(bufnr, nil)
        end
        rawset(diagnostic_cache, bufnr, nil)
      end,
    })
    keys = {}
    diag_ns_keys[bufnr] = keys
  end
  return keys
end

--- With the native store, `diagnostic_cache` holds the lists that the store declines because it
--- could not give them back exactly (a position that is no integer, a buffer that is no handle).
--- A list is in one of the two, never in both. The native store never raises: whatever it declines,
--- the code of nvim below handles, with nvim's results and errors in nvim's order.

--- Whether the native store may be asked about `bufnr`, a resolved buffer number.
local function is_native_buf(bufnr)
  return rvim_diag ~= nil
    and bufnr % 1 == 0
    and (diag_ns_keys[bufnr] ~= nil or (bufnr > 0 and bufnr < 2 ^ 31 and api.nvim_buf_is_valid(bufnr)))
end

--- Whether the native store may answer a query for `bufnr` (nil: all buffers).
local function is_native_query(bufnr)
  return rvim_diag ~= nil
    and next(diagnostic_cache) == nil
    and (bufnr == nil or is_native_buf(vim._resolve_bufnr(bufnr)))
end

--- Removes the list of a namespace, or of all namespaces, from the Lua cache.
local function drop_lua_list(bufnr, namespace)
  local lists = rawget(diagnostic_cache, bufnr)
  if lists then
    if namespace then
      lists[namespace] = nil
    end
    if namespace == nil or next(lists) == nil then
      rawset(diagnostic_cache, bufnr, nil)
    end
  end
end

--- The list of a namespace in `bufnr`, which must exist.
local function buf_diagnostics(bufnr, namespace)
  visit_buffer(bufnr)
  local lists = rawget(diagnostic_cache, bufnr)
  if lists and lists[namespace] then
    return lists[namespace]
  end
  if rvim_diag and bufnr % 1 == 0 and namespace % 1 == 0 and rvim_diag.diag_has(bufnr, namespace) then
    return rvim_diag.diag_get(bufnr, { namespace = namespace }, false, false)
  end
end

--- Everything that goes with a new list, once it is stored and before anything that may raise.
local function mark_diag_ns(bufnr, namespace, is_empty)
  local keys = visit_buffer(bufnr)
  if is_empty then
    keys[namespace] = nil
  else
    keys[namespace] = api.nvim_buf_is_valid(bufnr) and api.nvim_buf_get_changedtick(bufnr) or -1
  end
  if diag_templates[bufnr] then
    diag_templates[bufnr][namespace] = nil
  end
  if diag_unloaded_lists[bufnr] then
    diag_unloaded_lists[bufnr][namespace] = nil
  end
end
do
  setmetatable(diagnostic_cache, {
    --- @param t table<integer,vim.Diagnostic[]>
    --- @param bufnr integer
    __index = function(t, bufnr)
      assert(bufnr > 0, 'Invalid buffer number')
      visit_buffer(bufnr)
      t[bufnr] = {}
      return t[bufnr]
    end,
  })
end

--- @class (private) vim.diagnostic._extmark : vim.api.keyset.get_extmark_item
--- @field [1] integer extmark_id
--- @field [2] integer row
--- @field [3] integer col
--- @field [4] vim.api.keyset.extmark_details

--- @type table<integer,table<integer,vim.diagnostic._extmark[]>>
local diagnostic_cache_extmarks = setmetatable({}, bufnr_and_namespace_cacher_mt)

--- @type table<integer,true>
local diagnostic_attached_buffers = {}

--- @type table<integer,true|table<integer,true>>
local diagnostic_disabled = {}

--- @type table<integer,table<integer,table>>
local bufs_waiting_to_update = setmetatable({}, bufnr_and_namespace_cacher_mt)

--- @class vim.diagnostic.NS
--- @field name string
--- @field opts vim.diagnostic.Opts
--- @field user_data table
--- @field disabled? boolean

--- @type table<integer,vim.diagnostic.NS>
local all_namespaces = {}

---@param severity string|vim.diagnostic.Severity?
---@return vim.diagnostic.Severity?
local function to_severity(severity)
  if type(severity) == 'string' then
    local ret = M.severity[severity:upper()] --[[@as vim.diagnostic.Severity?]]
    if not ret then
      error(('Invalid severity: %s'):format(severity))
    end
    return ret
  end
  return severity --[[@as vim.diagnostic.Severity?]]
end

--- @param severity vim.diagnostic.SeverityFilter
--- @return fun(d: vim.Diagnostic):boolean
local function severity_predicate(severity)
  if type(severity) ~= 'table' then
    local severity0 = to_severity(severity)
    ---@param d vim.Diagnostic
    return function(d)
      return d.severity == severity0
    end
  end
  --- @diagnostic disable-next-line: undefined-field
  if severity.min or severity.max then
    --- @cast severity {min:vim.diagnostic.Severity,max:vim.diagnostic.Severity}
    local min_severity = to_severity(severity.min) or M.severity.HINT
    local max_severity = to_severity(severity.max) or M.severity.ERROR

    --- @param d vim.Diagnostic
    return function(d)
      return d.severity <= min_severity and d.severity >= max_severity
    end
  end

  --- @cast severity vim.diagnostic.Severity[]
  local severities = {} --- @type table<vim.diagnostic.Severity,true>
  for _, s in ipairs(severity) do
    severities[assert(to_severity(s))] = true
  end

  --- @param d vim.Diagnostic
  return function(d)
    return severities[d.severity]
  end
end

--- @param severity vim.diagnostic.SeverityFilter
--- @param diagnostics vim.Diagnostic[]
--- @return vim.Diagnostic[]
local function filter_by_severity(severity, diagnostics)
  if not severity then
    return diagnostics
  end
  return vim.tbl_filter(severity_predicate(severity), diagnostics)
end

--- @param bufnr integer
--- @return integer
local function count_sources(bufnr)
  if rvim_diag then
    visit_buffer(bufnr)
    return rvim_diag.diag_count_sources(bufnr)
  end
  local seen = {} --- @type table<string,true>
  local count = 0
  for _, namespace_diagnostics in pairs(diagnostic_cache[bufnr]) do
    for _, diagnostic in ipairs(namespace_diagnostics) do
      local source = diagnostic.source
      if source and not seen[source] then
        seen[source] = true
        count = count + 1
      end
    end
  end
  return count
end

--- @param diagnostics vim.Diagnostic[]
--- @return vim.Diagnostic[]
local function prefix_source(diagnostics)
  --- @param d vim.Diagnostic
  return vim.tbl_map(function(d)
    if not d.source then
      return d
    end

    local t = vim.deepcopy(d, true)
    t.message = string.format('%s: %s', d.source, d.message)
    return t
  end, diagnostics)
end

--- @param format fun(diagnostic: vim.Diagnostic): string?
--- @param diagnostics vim.Diagnostic[]
--- @return vim.Diagnostic[]
local function reformat_diagnostics(format, diagnostics)
  vim.validate('format', format, 'function')
  vim.validate('diagnostics', diagnostics, vim.islist, 'a list of diagnostics')

  local formatted = {}
  for _, diagnostic in ipairs(diagnostics) do
    local message = format(diagnostic)
    if message ~= nil then
      local formatted_diagnostic = vim.deepcopy(diagnostic, true)
      formatted_diagnostic.message = message
      table.insert(formatted, formatted_diagnostic)
    end
  end
  return formatted
end

--- @param option string
--- @param namespace integer?
--- @return table
local function enabled_value(option, namespace)
  local ns = namespace and M.get_namespace(namespace) or {}
  if ns.opts and type(ns.opts[option]) == 'table' then
    return ns.opts[option]
  end

  local global_opt = global_diagnostic_options[option]
  if type(global_opt) == 'table' then
    return global_opt
  end

  return {}
end

--- @param option string
--- @param value any?
--- @param namespace integer?
--- @param bufnr integer
--- @return any
local function resolve_optional_value(option, value, namespace, bufnr)
  if not value then
    return false
  elseif value == true then
    return enabled_value(option, namespace)
  elseif type(value) == 'function' then
    local val = value(namespace, bufnr) --- @type any
    if val == true then
      return enabled_value(option, namespace)
    else
      return val
    end
  elseif type(value) == 'table' then
    return value
  end
  error('Unexpected option type: ' .. vim.inspect(value))
end

--- @param opts vim.diagnostic.Opts?
--- @param namespace integer?
--- @param bufnr integer
--- @return vim.diagnostic.OptsResolved
local function get_resolved_options(opts, namespace, bufnr)
  local ns = namespace and M.get_namespace(namespace) or {}
  -- Do not use tbl_deep_extend so that an empty table can be used to reset to default values
  local resolved = vim.tbl_extend('keep', opts or {}, ns.opts or {}, global_diagnostic_options) --- @type table<string,any>
  for k in pairs(global_diagnostic_options) do
    if resolved[k] ~= nil then
      resolved[k] = resolve_optional_value(k, resolved[k], namespace, bufnr)
    end
  end
  return resolved --[[@as vim.diagnostic.OptsResolved]]
end

-- Default diagnostic highlights
local diagnostic_severities = {
  [M.severity.ERROR] = { ctermfg = 1, guifg = 'Red' },
  [M.severity.WARN] = { ctermfg = 3, guifg = 'Orange' },
  [M.severity.INFO] = { ctermfg = 4, guifg = 'LightBlue' },
  [M.severity.HINT] = { ctermfg = 7, guifg = 'LightGrey' },
}

--- Make a map from vim.diagnostic.Severity -> Highlight Name
--- @param base_name string
--- @return table<vim.diagnostic.Severity,string>
local function make_highlight_map(base_name)
  local result = {} --- @type table<vim.diagnostic.Severity,string>
  for k in pairs(diagnostic_severities) do
    local name = severity_invert[k]
    result[k] = ('Diagnostic%s%s%s'):format(base_name, name:sub(1, 1), name:sub(2):lower())
  end

  return result
end

local virtual_text_highlight_map = make_highlight_map('VirtualText')
local virtual_lines_highlight_map = make_highlight_map('VirtualLines')
local underline_highlight_map = make_highlight_map('Underline')
local floating_highlight_map = make_highlight_map('Floating')
local sign_highlight_map = make_highlight_map('Sign')

--- Get a position based on an extmark referenced by `_extmark_id` field
--- @param diagnostic vim.Diagnostic
--- @return integer lnum
--- @return integer col
--- @return integer end_lnum
--- @return integer end_col
--- @return boolean valid
local function get_logical_pos(diagnostic)
  if not diagnostic._extmark_id then
    return diagnostic.lnum, diagnostic.col, diagnostic.end_lnum, diagnostic.end_col, true
  end

  local ns = M.get_namespace(diagnostic.namespace)
  local extmark = api.nvim_buf_get_extmark_by_id(
    diagnostic.bufnr,
    ns.user_data.location_ns,
    diagnostic._extmark_id,
    { details = true }
  )
  if next(extmark) == nil then
    return diagnostic.lnum, diagnostic.col, diagnostic.end_lnum, diagnostic.end_col, true
  end
  return extmark[1], extmark[2], extmark[3].end_row, extmark[3].end_col, not extmark[3].invalid
end

--- @param diagnostics vim.Diagnostic[]
--- @param use_logical_pos boolean
--- @return table<integer,vim.Diagnostic[]>
local function diagnostic_lines(diagnostics, use_logical_pos)
  if not diagnostics then
    return {}
  end

  local diagnostics_by_line = {} --- @type table<integer,vim.Diagnostic[]>
  for _, diagnostic in ipairs(diagnostics) do
    local lnum ---@type integer
    local valid ---@type boolean

    if use_logical_pos then
      lnum, _, _, _, valid = get_logical_pos(diagnostic)
    else
      lnum, valid = diagnostic.lnum, true
    end

    if valid then
      local line_diagnostics = diagnostics_by_line[lnum]
      if not line_diagnostics then
        line_diagnostics = {}
        diagnostics_by_line[lnum] = line_diagnostics
      end
      table.insert(line_diagnostics, diagnostic)
    end
  end
  return diagnostics_by_line
end

--- @param diagnostics table<integer, vim.Diagnostic[]>
--- @return vim.Diagnostic[]
local function diagnostics_at_cursor(diagnostics)
  local lnum = api.nvim_win_get_cursor(0)[1] - 1

  if diagnostics[lnum] ~= nil then
    return diagnostics[lnum]
  end

  local cursor_diagnostics = {}
  for _, line_diags in pairs(diagnostics) do
    for _, diag in ipairs(line_diags) do
      if diag.end_lnum and lnum >= diag.lnum and lnum <= diag.end_lnum then
        table.insert(cursor_diagnostics, diag)
      end
    end
  end
  return cursor_diagnostics
end

--- @param namespace integer
--- @param bufnr integer
--- @param d vim.Diagnostic.Set
local function norm_diag(bufnr, namespace, d)
  vim.validate('diagnostic.lnum', d.lnum, 'number')
  local d1 = d --[[@as vim.Diagnostic]]
  d1.severity = d.severity and to_severity(d.severity) or M.severity.ERROR
  d1.end_lnum = d.end_lnum or d.lnum
  d1.col = d.col or 0
  d1.end_col = d.end_col or d.col or 0
  d1.namespace = namespace
  d1.bufnr = bufnr
end

--- @param bufnr integer
--- @param last integer
local function restore_extmarks(bufnr, last)
  for ns, extmarks in pairs(diagnostic_cache_extmarks[bufnr]) do
    local extmarks_current = api.nvim_buf_get_extmarks(bufnr, ns, 0, -1, { details = true })
    local found = {} --- @type table<integer,true>
    for _, extmark in ipairs(extmarks_current) do
      -- nvim_buf_set_lines will move any extmark to the line after the last
      -- nvim_buf_set_text will move any extmark to the last line
      if extmark[2] ~= last + 1 then
        found[extmark[1]] = true
      end
    end
    for _, extmark in ipairs(extmarks) do
      if not found[extmark[1]] then
        local opts = extmark[4]
        --- @diagnostic disable-next-line: inject-field
        opts.id = extmark[1]
        pcall(api.nvim_buf_set_extmark, bufnr, ns, extmark[2], extmark[3], opts)
      end
    end
  end
end

--- @param namespace integer
--- @param bufnr? integer
local function save_extmarks(namespace, bufnr)
  bufnr = vim._resolve_bufnr(bufnr)
  if not diagnostic_attached_buffers[bufnr] then
    api.nvim_buf_attach(bufnr, false, {
      on_lines = function(_, _, _, _, _, last)
        restore_extmarks(bufnr, last - 1)
      end,
      on_detach = function()
        diagnostic_cache_extmarks[bufnr] = nil
      end,
    })
    diagnostic_attached_buffers[bufnr] = true
  end
  diagnostic_cache_extmarks[bufnr][namespace] =
    api.nvim_buf_get_extmarks(bufnr, namespace, 0, -1, { details = true })
end

--- Create a function that converts a diagnostic severity to an extmark priority.
--- @param priority integer Base priority
--- @param opts vim.diagnostic.OptsResolved
--- @return fun(severity: vim.diagnostic.Severity): integer
local function severity_to_extmark_priority(priority, opts)
  if opts.severity_sort then
    if type(opts.severity_sort) == 'table' and opts.severity_sort.reverse then
      return function(severity)
        return priority + (severity - vim.diagnostic.severity.ERROR)
      end
    end

    return function(severity)
      return priority + (vim.diagnostic.severity.HINT - severity)
    end
  end

  return function()
    return priority
  end
end

--- @type table<string,true>
local registered_autocmds = {}

local function make_augroup_key(namespace, bufnr)
  local ns = M.get_namespace(namespace)
  return string.format('nvim.diagnostic.insertleave.%s.%s', bufnr, ns.name)
end

--- @param namespace integer
--- @param bufnr integer
local function execute_scheduled_display(namespace, bufnr)
  local args = bufs_waiting_to_update[bufnr][namespace]
  if not args then
    return
  end

  -- Clear the args so we don't display unnecessarily.
  bufs_waiting_to_update[bufnr][namespace] = nil

  M.show(namespace, bufnr, nil, args)
end

--- Table of autocmd events to fire the update for displaying new diagnostic information
local insert_leave_auto_cmds = { 'InsertLeave', 'CursorHoldI' }

--- @param namespace integer
--- @param bufnr integer
--- @param args vim.diagnostic.OptsResolved
local function schedule_display(namespace, bufnr, args)
  bufs_waiting_to_update[bufnr][namespace] = args

  local key = make_augroup_key(namespace, bufnr)
  if not registered_autocmds[key] then
    local group = api.nvim_create_augroup(key, { clear = true })
    api.nvim_create_autocmd(insert_leave_auto_cmds, {
      group = group,
      buf = bufnr,
      callback = function()
        execute_scheduled_display(namespace, bufnr)
      end,
      desc = 'vim.diagnostic: display diagnostics',
    })
    registered_autocmds[key] = true
  end
end

--- @param namespace integer
--- @param bufnr integer
local function clear_scheduled_display(namespace, bufnr)
  local key = make_augroup_key(namespace, bufnr)

  if registered_autocmds[key] then
    api.nvim_del_augroup_by_name(key)
    registered_autocmds[key] = nil
  end
end

local function is_enabled_pair(b, ns_id)
  return M.is_enabled({ bufnr = b, ns_id = ns_id })
end

--- The parts of a query in the order nvim looks at the diagnostics: buffer 1, namespace 1, buffer 2, ...
--- (namespaces as in `opts` where false). Nil if the native store answers the query in this order.
--- @param resolved integer?
--- @param opts vim.diagnostic.GetOpts?
--- @return (integer|false)[]?
local function diag_parts(resolved, opts)
  local by_namespace = opts == nil or opts.namespace == nil
  if resolved ~= nil then
    local bt = by_namespace and diag_ns_keys[resolved]
    local first_ns = bt and next(bt)
    if not first_ns or next(bt, first_ns) == nil then
      return nil
    end
    local parts = {}
    for namespace in pairs(bt) do
      parts[#parts + 1] = resolved
      parts[#parts + 1] = namespace
    end
    return parts
  end
  local bufs = {} --- @type integer[]
  for bufnr, namespaces in pairs(diag_ns_keys) do
    if next(namespaces) ~= nil then
      bufs[#bufs + 1] = bufnr
    end
  end
  if #bufs == 0 or (#bufs == 1 and not by_namespace) then
    return nil
  end
  local parts = {}
  for _, bufnr in ipairs(bufs) do
    if by_namespace then
      for namespace in pairs(diag_ns_keys[bufnr]) do
        parts[#parts + 1] = bufnr
        parts[#parts + 1] = namespace
      end
    else
      parts[#parts + 1] = bufnr
      parts[#parts + 1] = false
    end
  end
  return parts
end

--- The options of one part after the other: `opts`, or a copy whose namespace is set for each part.
local function part_options(parts, opts)
  if not parts[2] then
    return opts
  end
  local copy = {}
  for k, v in pairs(opts or {}) do
    copy[k] = v
  end
  return copy
end

--- Returns nil if the native store declines the query, as it does with options that are not a table.
local function diag_get_ordered(resolved, opts, clamp, deep_copy)
  if opts ~= nil and type(opts) ~= 'table' then
    return nil
  end
  local parts = diag_parts(resolved, opts)
  if not parts then
    return rvim_diag.diag_get(resolved, opts, clamp, deep_copy, is_enabled_pair)
  end
  local part_opts = part_options(parts, opts)
  local out = {}
  local n = 0
  for i = 1, #parts, 2 do
    if parts[i + 1] then
      part_opts.namespace = parts[i + 1]
    end
    local part = rvim_diag.diag_get(parts[i], part_opts, clamp, deep_copy, is_enabled_pair)
    if not part then
      return nil
    end
    for k = 1, #part do
      n = n + 1
      out[n] = part[k]
    end
  end
  return out
end

--- Returns nil if the native store declines the query, as it does with options that are not a table.
local function diag_count_ordered(resolved, opts)
  if opts ~= nil and type(opts) ~= 'table' then
    return nil
  end
  local count = {} --- @type table<integer,integer>
  local parts = diag_parts(resolved, opts)
  if not parts then
    return rvim_diag.diag_count(resolved, opts, is_enabled_pair, count) and count or nil
  end
  local part_opts = part_options(parts, opts)
  for i = 1, #parts, 2 do
    if parts[i + 1] then
      part_opts.namespace = parts[i + 1]
    end
    if not rvim_diag.diag_count(parts[i], part_opts, is_enabled_pair, count) then
      return nil
    end
  end
  return count
end

--- Creates the entry of the buffer of an answered query where nvim's loop over the namespaces does.
--- @param resolved integer
--- @param opts vim.diagnostic.GetOpts?
local function visit_queried(resolved, opts)
  local namespace = opts and opts.namespace
  if type(namespace) ~= 'table' or namespace[1] ~= nil then
    visit_buffer(resolved)
  end
end

--- @param bufnr integer?
--- @param opts vim.diagnostic.GetOpts?
--- @param clamp boolean
--- @return vim.Diagnostic[]
local function get_diagnostics(bufnr, opts, clamp)
  if is_native_query(bufnr) then
    local resolved = bufnr and vim._resolve_bufnr(bufnr)
    local result = diag_get_ordered(resolved, opts, clamp, false)
    if result then
      if resolved and not diag_ns_keys[resolved] then
        visit_queried(resolved, opts)
      end
      return result
    end
  end
  opts = opts or {}

  local namespace = opts.namespace

  if type(namespace) == 'number' then
    namespace = { namespace }
  end

  ---@cast namespace integer[]

  --- @type vim.Diagnostic[]
  local diagnostics = {}

  -- Memoized results of buf_line_count per bufnr
  --- @type table<integer,integer>
  local buf_line_count = setmetatable({}, {
    --- @param t table<integer,integer>
    --- @param k integer
    --- @return integer
    __index = function(t, k)
      t[k] = api.nvim_buf_line_count(k)
      return rawget(t, k)
    end,
  })

  local match_severity = opts.severity and severity_predicate(opts.severity)
    or function(_)
      return true
    end

  ---@param b integer
  ---@param d vim.Diagnostic
  local match_enablement = function(d, b)
    if opts.enabled == nil then
      return true
    end

    local enabled = M.is_enabled({ bufnr = b, ns_id = d.namespace })

    return (enabled and opts.enabled) or (not enabled and not opts.enabled)
  end

  ---@param b integer
  ---@param d vim.Diagnostic
  local function add(b, d)
    if
      match_severity(d)
      and match_enablement(d, b)
      and (not opts.lnum or (opts.lnum >= d.lnum and opts.lnum <= (d.end_lnum or d.lnum)))
    then
      if clamp and api.nvim_buf_is_loaded(b) then
        local line_count = buf_line_count[b] - 1
        if
          d.lnum > line_count
          or d.end_lnum > line_count
          or d.lnum < 0
          or d.end_lnum < 0
          or d.col < 0
          or d.end_col < 0
        then
          d = vim.deepcopy(d, true)
          d.lnum = math.max(math.min(d.lnum, line_count), 0)
          d.end_lnum = math.max(math.min(d.end_lnum, line_count), 0)
          d.col = math.max(d.col, 0)
          d.end_col = math.max(d.end_col, 0)
        end
      end
      table.insert(diagnostics, d)
    end
  end

  --- @param buf integer
  --- @param diags vim.Diagnostic[]
  local function add_all_diags(buf, diags)
    for _, diagnostic in pairs(diags) do
      add(buf, diagnostic)
    end
  end

  if not namespace and not bufnr then
    for _, buf in ipairs(vim.tbl_keys(diag_ns_keys)) do
      for _, iter_namespace in ipairs(vim.tbl_keys(visit_buffer(buf))) do
        add_all_diags(buf, buf_diagnostics(buf, iter_namespace))
      end
    end
  elseif not namespace then
    bufnr = vim._resolve_bufnr(bufnr)
    for _, iter_namespace in ipairs(vim.tbl_keys(visit_buffer(bufnr))) do
      add_all_diags(bufnr, buf_diagnostics(bufnr, iter_namespace))
    end
  elseif bufnr == nil then
    for _, buf in ipairs(vim.tbl_keys(diag_ns_keys)) do
      for _, iter_namespace in ipairs(namespace) do
        add_all_diags(buf, buf_diagnostics(buf, iter_namespace) or {})
      end
    end
  else
    bufnr = vim._resolve_bufnr(bufnr)
    for _, iter_namespace in ipairs(namespace) do
      add_all_diags(bufnr, buf_diagnostics(bufnr, iter_namespace) or {})
    end
  end

  return diagnostics
end

--- @param loclist boolean
--- @param opts vim.diagnostic.setqflist.Opts|vim.diagnostic.setloclist.Opts?
local function set_list(loclist, opts)
  opts = opts or {}
  local open = if_nil(opts.open, true)
  local title = opts.title or 'Diagnostics'
  local winnr = opts.winnr or 0
  local bufnr --- @type integer?
  if loclist then
    bufnr = api.nvim_win_get_buf(winnr)
  end
  -- Don't clamp line numbers since the quickfix list can already handle line
  -- numbers beyond the end of the buffer
  local diagnostics = get_diagnostics(bufnr, opts --[[@as vim.diagnostic.GetOpts]], false)
  if opts.format then
    diagnostics = reformat_diagnostics(opts.format, diagnostics)
  end
  local items = M.toqflist(diagnostics)
  local qf_id = nil
  if loclist then
    vim.fn.setloclist(winnr, {}, 'u', { title = title, items = items })
  else
    qf_id = get_qf_id_for_title(title)

    -- If we already have a diagnostics quickfix, update it rather than creating a new one.
    -- This avoids polluting the finite set of quickfix lists, and preserves the currently selected
    -- entry.
    vim.fn.setqflist({}, qf_id and 'u' or ' ', {
      title = title,
      items = items,
      id = qf_id,
    })
  end

  if open then
    if not loclist then
      -- First navigate to the diagnostics quickfix list.
      --- @type integer
      local nr = vim.fn.getqflist({ id = qf_id, nr = 0 }).nr
      api.nvim_command(('silent %dchistory'):format(nr))

      -- Now open the quickfix list.
      api.nvim_command('botright cwindow')
    else
      api.nvim_command('lwindow')
    end
  end
end

--- @param a vim.Diagnostic
--- @param b vim.Diagnostic
--- @param primary_key string Primary sort key ('severity', 'col', etc)
--- @param reverse boolean Whether to reverse primary comparison
--- @param col_fn (fun(diagnostic: vim.Diagnostic): integer)? Optional function to get column value
--- @return boolean
local function diagnostic_cmp(a, b, primary_key, reverse, col_fn)
  local a_val, b_val --- @type integer, integer
  if col_fn then
    a_val, b_val = col_fn(a), col_fn(b)
  else
    a_val = a[primary_key] --[[@as integer]]
    b_val = b[primary_key] --[[@as integer]]
  end

  local cmp = function(x, y)
    if reverse then
      return x > y
    else
      return x < y
    end
  end

  if a_val ~= b_val then
    return cmp(a_val, b_val)
  end
  if a.lnum ~= b.lnum then
    return cmp(a.lnum, b.lnum)
  end
  if a.col ~= b.col then
    return cmp(a.col, b.col)
  end
  if a.end_lnum ~= b.end_lnum then
    return cmp(a.end_lnum, b.end_lnum)
  end
  if a.end_col ~= b.end_col then
    return cmp(a.end_col, b.end_col)
  end

  return cmp(a._extmark_id or 0, b._extmark_id or 0)
end

--- Jump to the diagnostic with the highest severity. First sort the
--- diagnostics by severity. The first diagnostic then contains the highest severity, and we can
--- discard all diagnostics with a lower severity.
--- @param diagnostics vim.Diagnostic[]
local function filter_highest(diagnostics)
  table.sort(diagnostics, function(a, b)
    return diagnostic_cmp(a, b, 'severity', false)
  end)

  -- Find the first diagnostic where the severity does not match the highest severity, and remove
  -- that element and all subsequent elements from the array
  local worst = (diagnostics[1] or {}).severity
  local len = #diagnostics
  for i = 2, len do
    if diagnostics[i].severity ~= worst then
      for j = i, len do
        diagnostics[j] = nil
      end
      break
    end
  end
end

--- @param search_forward boolean
--- @param opts vim.diagnostic.JumpOpts?
--- @param use_logical_pos boolean
--- @return vim.Diagnostic?
local function next_diagnostic(search_forward, opts, use_logical_pos)
  opts = opts or {}
  --- @cast opts vim.diagnostic.JumpOpts1

  -- Support deprecated win_id alias
  if opts.win_id then
    vim.deprecate('opts.win_id', 'opts.winid', '0.13')
    opts.winid = opts.win_id
    opts.win_id = nil --- @diagnostic disable-line
  end

  -- Support deprecated cursor_position alias
  if opts.cursor_position then
    vim.deprecate('opts.cursor_position', 'opts.pos', '0.13')
    opts.pos = opts.cursor_position
    opts.cursor_position = nil --- @diagnostic disable-line
  end

  local winid = opts.winid or api.nvim_get_current_win()
  local bufnr = api.nvim_win_get_buf(winid)
  local position = opts.pos or api.nvim_win_get_cursor(winid)

  -- Adjust row to be 0-indexed
  position[1] = position[1] - 1

  local wrap = if_nil(opts.wrap, true)

  local diagnostics = get_diagnostics(bufnr, opts, true)

  if opts._highest then
    filter_highest(diagnostics)
  end

  local line_diagnostics = diagnostic_lines(diagnostics, use_logical_pos)

  --- @param diagnostic vim.Diagnostic
  --- @return integer
  local function col_fn(diagnostic)
    return use_logical_pos and select(2, get_logical_pos(diagnostic)) or diagnostic.col
  end

  local line_count = api.nvim_buf_line_count(bufnr)
  for i = 0, line_count do
    local offset = i * (search_forward and 1 or -1)
    local lnum = position[1] + offset
    if lnum < 0 or lnum >= line_count then
      if not wrap then
        return
      end
      lnum = (lnum + line_count) % line_count
    end
    if line_diagnostics[lnum] and not vim.tbl_isempty(line_diagnostics[lnum]) then
      local line_length = #api.nvim_buf_get_lines(bufnr, lnum, lnum + 1, true)[1]
      --- @type function, function
      local sort_diagnostics, is_next
      if search_forward then
        sort_diagnostics = function(a, b)
          return diagnostic_cmp(a, b, 'col', false, col_fn)
        end
        is_next = function(d)
          return math.min(col_fn(d), math.max(line_length - 1, 0)) > position[2]
        end
      else
        sort_diagnostics = function(a, b)
          return diagnostic_cmp(a, b, 'col', true, col_fn)
        end
        is_next = function(d)
          return math.min(col_fn(d), math.max(line_length - 1, 0)) < position[2]
        end
      end
      table.sort(line_diagnostics[lnum], sort_diagnostics)
      if i == 0 then
        for _, v in
          pairs(line_diagnostics[lnum] --[[@as table<string,any>]])
        do
          if is_next(v) then
            return v
          end
        end
      else
        return line_diagnostics[lnum][1]
      end
    end
  end
end

--- Move the cursor to the given diagnostic.
---
--- @param diagnostic vim.Diagnostic?
--- @param opts vim.diagnostic.JumpOpts?
local function goto_diagnostic(diagnostic, opts)
  if not diagnostic then
    api.nvim_echo({ { 'No more valid diagnostics to move to', 'WarningMsg' } }, true, {})
    return
  end

  opts = opts or {}
  --- @cast opts vim.diagnostic.JumpOpts1

  -- Support deprecated win_id alias
  if opts.win_id then
    vim.deprecate('opts.win_id', 'opts.winid', '0.13')
    opts.winid = opts.win_id
    opts.win_id = nil --- @diagnostic disable-line
  end

  local winid = opts.winid or api.nvim_get_current_win()

  local lnum, col = get_logical_pos(diagnostic)

  vim._with({ win = winid }, function()
    -- Save position in the window's jumplist
    vim.cmd("normal! m'")
    api.nvim_win_set_cursor(winid, { lnum + 1, col })
    -- Open folds under the cursor
    vim.cmd('normal! zv')
  end)

  if opts.float then
    vim.deprecate('opts.float', 'opts.on_jump', '0.14')
    local float_opts = opts.float
    float_opts = type(float_opts) == 'table' and float_opts or {}

    opts.on_jump = function(_, bufnr)
      M.open_float(vim.tbl_extend('keep', float_opts, {
        bufnr = bufnr,
        scope = 'cursor',
        focus = false,
      }))
    end

    opts.float = nil ---@diagnostic disable-line
  end

  if opts.on_jump then
    vim.schedule(function()
      opts.on_jump(diagnostic, api.nvim_win_get_buf(winid))
    end)
  end
end

--- Configure diagnostic options globally or for a specific diagnostic
--- namespace.
---
--- Configuration can be specified globally, per-namespace, or ephemerally
--- (i.e. only for a single call to |vim.diagnostic.set()| or
--- |vim.diagnostic.show()|). Ephemeral configuration has highest priority,
--- followed by namespace configuration, and finally global configuration.
---
--- For example, if a user enables virtual text globally with
---
--- ```lua
--- vim.diagnostic.config({ virtual_text = true })
--- ```
---
--- and a diagnostic producer sets diagnostics with
---
--- ```lua
--- vim.diagnostic.set(ns, 0, diagnostics, { virtual_text = false })
--- ```
---
--- then virtual text will not be enabled for those diagnostics.
---
---@param opts vim.diagnostic.Opts? When omitted or `nil`, retrieve the current
---       configuration. Otherwise, a configuration table (see |vim.diagnostic.Opts|).
---@param namespace integer? Update the options for the given namespace.
---                          When omitted, update the global diagnostic options.
---@return vim.diagnostic.Opts? : Current diagnostic config if {opts} is omitted.
function M.config(opts, namespace)
  vim.validate('opts', opts, 'table', true)
  vim.validate('namespace', namespace, 'number', true)

  local t --- @type vim.diagnostic.Opts
  if namespace then
    local ns = M.get_namespace(namespace)
    t = ns.opts
  else
    t = global_diagnostic_options
  end

  if not opts then
    -- Return current config
    return vim.deepcopy(t, true)
  end

  local jump_opts = opts.jump --[[@as vim.diagnostic.JumpOpts1]]
  if jump_opts and jump_opts.float ~= nil then ---@diagnostic disable-line
    vim.deprecate('opts.jump.float', 'opts.jump.on_jump', '0.14')

    local float_opts = jump_opts.float
    if float_opts then
      float_opts = type(float_opts) == 'table' and float_opts or {}

      jump_opts.on_jump = function(_, bufnr)
        M.open_float(vim.tbl_extend('keep', float_opts, {
          bufnr = bufnr,
          scope = 'cursor',
          focus = false,
        }))
      end
    end

    opts.jump.float = nil ---@diagnostic disable-line
  end

  for k, v in
    pairs(opts --[[@as table<any,any>]])
  do
    t[k] = v
  end

  for _, bufnr in ipairs(vim.tbl_keys(diag_ns_keys)) do
    for _, ns in ipairs(vim.tbl_keys(visit_buffer(bufnr))) do
      if namespace == nil or namespace == ns then
        M.show(ns, bufnr)
      end
    end
  end
end

--- Execute a given function now if the given buffer is already loaded or once it is loaded later.
---
---@param bufnr integer Buffer number
---@param fn fun()
---@return integer?
local function once_buf_loaded(bufnr, fn)
  if api.nvim_buf_is_loaded(bufnr) then
    fn()
  else
    api.nvim_create_autocmd('BufRead', {
      buf = bufnr,
      once = true,
      callback = function()
        fn()
      end,
    })
  end
end

--- @type integer?
local status_autocmd_id

local function needs_diag_changed_data()
  if
    api.nvim_exec_autocmds == orig_exec_autocmds
    and api.nvim_get_autocmds == orig_get_autocmds
  then
    local aus = orig_get_autocmds({ event = 'DiagnosticChanged' })
    if #aus == 0 or (#aus == 1 and aus[1].id == status_autocmd_id) then
      return false
    end
  end
  return true
end

local function place_diag_extmarks_lua(bufnr, location_ns, diagnostics, ids)
  api.nvim_buf_clear_namespace(bufnr, location_ns, 0, -1)
  local lines = api.nvim_buf_get_lines(bufnr, 0, -1, true)
  local extmark_opts = { end_row = 0, end_col = 0, invalidate = true }
  for i, diagnostic in ipairs(diagnostics) do
    local last_row = #lines - 1
    local row = math.max(0, math.min(diagnostic.lnum, last_row))
    local row_len = #lines[row + 1]
    local col = math.max(0, math.min(diagnostic.col, row_len - 1))

    local end_row = math.max(0, math.min(diagnostic.end_lnum or row, last_row))
    local end_row_len = #lines[end_row + 1]
    local end_col = math.max(0, math.min(diagnostic.end_col or col, end_row_len))

    if end_row == row then
      if end_col == col then
        end_col = math.min(end_col + 1, end_row_len)
      end
    else
      if end_col == 0 then
        end_row = end_row - 1

        local end_line = lines[end_row + 1]

        if not end_line then
          error(
            'Failed to adjust diagnostic position to the end of a previous line. #lines in a buffer: '
              .. #lines
              .. ', lnum: '
              .. diagnostic.lnum
              .. ', col: '
              .. diagnostic.col
              .. ', end_lnum: '
              .. diagnostic.end_lnum
              .. ', end_col: '
              .. diagnostic.end_col
          )
        end

        end_col = #end_line
      end
    end

    extmark_opts.end_row = end_row
    extmark_opts.end_col = end_col
    local id = api.nvim_buf_set_extmark(bufnr, location_ns, row, col, extmark_opts)
    diagnostic._extmark_id = id
    ids[i] = id
  end
end

--- Places the extmarks of `diagnostics`, the list of a namespace in the native store. Like the list
--- of nvim, the store keeps the ids of the extmarks that were placed before a position raised.
local function place_stored_extmarks(bufnr, namespace, location_ns, diagnostics)
  local ids = table_new(#diagnostics, 0)
  local ok, err = pcall(place_diag_extmarks_lua, bufnr, location_ns, diagnostics, ids)
  rvim_diag.diag_set_extmark_ids(bufnr, namespace, ids)
  if not ok then
    error(err, 0)
  end
end

local lsp_sev_map = { Error = 1, Warning = 2, Information = 3, Hint = 4 }

local function set_diag_template(bufnr, namespace, tmpl)
  local bt = diag_templates[bufnr]
  if not bt then
    bt = {}
    diag_templates[bufnr] = bt
  end
  bt[namespace] = tmpl
end

local function clone_plain_template(tmpl)
  local src = tmpl.src
  local ids = tmpl.ids
  local bufnr = tmpl.bufnr
  local ns = tmpl.ns
  local n = #src
  local out = table_new(n, 0)
  local NIL = vim.NIL
  local sev_tbl = M.severity
  for i = 1, n do
    local d = src[i]
    local c = table_new(0, 12)
    local lnum = d.lnum
    local col = d.col or 0
    c.bufnr = bufnr
    c.namespace = ns
    c.lnum = lnum
    c.col = col
    c.end_lnum = d.end_lnum or lnum
    c.end_col = d.end_col or col
    local sev = d.severity
    c.severity = type(sev) == 'string' and sev_tbl[sev:upper()] or sev or 1
    c.message = d.message
    c.source = d.source
    c.code = d.code
    local tags = d._tags
    if tags ~= nil then
      c._tags = { deprecated = tags.deprecated, unnecessary = tags.unnecessary }
    end
    local eid = ids[i]
    if eid ~= 0 then
      c._extmark_id = eid
    end
    local ud = d.user_data
    if ud ~= nil then
      local udt = type(ud)
      if udt == 'table' then
        c.user_data = vim.deepcopy(ud, true)
      elseif udt == 'userdata' or udt == 'thread' then
        if ud == NIL then
          c.user_data = NIL
        else
          error('Cannot deepcopy object of type ' .. udt)
        end
      else
        c.user_data = ud
      end
    end
    out[i] = c
  end
  return out
end

local function clone_lsp_template(tmpl)
  local src = tmpl.src
  local meta = tmpl.meta
  local bufnr = tmpl.bufnr
  local ns = tmpl.ns
  local n = #src
  local out = table_new(n, 0)
  for i = 1, n do
    local ld = src[i]
    local r = ld.range
    local s, e = r.start, r['end']
    local base = (i - 1) * 3
    local c = table_new(0, 12)
    c.bufnr = bufnr
    c.namespace = ns
    c.lnum = math.max(0, s.line)
    c.col = meta[base + 1]
    c.end_lnum = math.max(0, e.line)
    c.end_col = meta[base + 2]
    local sev = ld.severity
    c.severity = type(sev) == 'string' and lsp_sev_map[sev] or sev or 1
    c.message = ld.message
    c.source = ld.source
    c.code = ld.code
    local tags = ld.tags
    if tags ~= nil and #tags > 0 then
      local t = {}
      for ti = 1, #tags do
        local tv = tags[ti]
        if tv == 1 then
          t.unnecessary = true
        elseif tv == 2 then
          t.deprecated = true
        end
      end
      c._tags = t
    end
    local eid = meta[base + 3]
    if eid ~= 0 then
      c._extmark_id = eid
    end
    local ls_copy = table_new(0, 6)
    ls_copy.range = {
      start = { line = s.line, character = s.character },
      ['end'] = { line = e.line, character = e.character },
    }
    ls_copy.severity = ld.severity
    ls_copy.code = ld.code
    ls_copy.source = ld.source
    ls_copy.message = ld.message
    if tags ~= nil then
      local tc = table_new(#tags, 0)
      for ti = 1, #tags do
        tc[ti] = tags[ti]
      end
      ls_copy.tags = tc
    end
    c.user_data = { lsp = ls_copy }
    out[i] = c
  end
  return out
end

local function clone_template(tmpl)
  if tmpl.kind == 'lsp' then
    return clone_lsp_template(tmpl)
  end
  return clone_plain_template(tmpl)
end

local function fire_diag_changed(bufnr, namespace, fallback_diagnostics, force_convert)
  if
    not force_convert
    and api.nvim_exec_autocmds == orig_exec_autocmds
    and api.nvim_get_autocmds == orig_get_autocmds
  then
    if not needs_diag_changed_data() then
      orig_exec_autocmds('DiagnosticChanged', {
        modeline = false,
        buf = bufnr,
      })
      return
    end
    local bt = diag_templates[bufnr]
    local tmpl = bt and bt[namespace] or nil
    local mat_fn = tmpl and function()
      return clone_template(tmpl)
    end or nil
    if
      rvim_diag
      and rvim_diag.exec_diag_changed
      and rvim_diag.exec_diag_changed(bufnr, namespace, status_autocmd_id, mat_fn)
    then
      return
    end
  end
  local diags = fallback_diagnostics
    or rvim_diag.diag_get(bufnr, { namespace = namespace }, false, false)
  api.nvim_exec_autocmds('DiagnosticChanged', {
    modeline = false,
    buf = bufnr,
    data = { diagnostics = diags },
  })
end

--- Fast-path LSP diagnostic setter (internal). Returns true if handled natively in Rust.
--- @package
function M._set_lsp(namespace, bufnr, lsp_diagnostics, encoding)
  if
    not rvim_diag
    or not rvim_diag.lsp_diag_set
    or api.nvim_buf_set_extmark ~= orig_set_extmark
    or api.nvim_buf_get_lines ~= orig_get_lines
    or not api.nvim_buf_is_loaded(bufnr)
  then
    return false
  end
  bufnr = vim._resolve_bufnr(bufnr)
  local ns = M.get_namespace(namespace)
  if not ns.user_data.location_ns then
    ns.user_data.location_ns =
      api.nvim_create_namespace(string.format('nvim.%s.diagnostic', ns.name))
  end
  api.nvim_buf_clear_namespace(bufnr, ns.user_data.location_ns, 0, -1)
  local ok, extmarks_placed, is_simple_lsp, meta =
    rvim_diag.lsp_diag_set(bufnr, namespace, ns.user_data.location_ns, lsp_diagnostics, encoding)
  if not ok then
    return false
  end
  drop_lua_list(bufnr, namespace)
  mark_diag_ns(bufnr, namespace, next(lsp_diagnostics) == nil)
  if not extmarks_placed then
    local diags = rvim_diag.diag_get(bufnr, { namespace = namespace }, false, false)
    place_stored_extmarks(bufnr, namespace, ns.user_data.location_ns, diags)
  elseif is_simple_lsp and meta then
    set_diag_template(bufnr, namespace, {
      kind = 'lsp',
      src = lsp_diagnostics,
      meta = meta,
      bufnr = bufnr,
      ns = namespace,
    })
  end
  M.show(namespace, bufnr, nil, nil)
  fire_diag_changed(bufnr, namespace, nil)
  return true
end

--- Fast-path commit for background-parsed `textDocument/publishDiagnostics` (internal).
--- @package
function M._set_lsp_parsed(namespace, bufnr, job_id, encoding)
  if
    not rvim_diag
    or not rvim_diag.diag_commit_parsed
    or api.nvim_buf_set_extmark ~= orig_set_extmark
    or api.nvim_buf_get_lines ~= orig_get_lines
    or not api.nvim_buf_is_loaded(bufnr)
  then
    return false
  end
  bufnr = vim._resolve_bufnr(bufnr)
  local ns = M.get_namespace(namespace)
  if not ns.user_data.location_ns then
    ns.user_data.location_ns =
      api.nvim_create_namespace(string.format('nvim.%s.diagnostic', ns.name))
  end
  api.nvim_buf_clear_namespace(bufnr, ns.user_data.location_ns, 0, -1)
  local ok, extmarks_placed =
    rvim_diag.diag_commit_parsed(job_id, bufnr, namespace, ns.user_data.location_ns, encoding)
  if not ok then
    return false
  end
  drop_lua_list(bufnr, namespace)
  mark_diag_ns(bufnr, namespace, not rvim_diag.diag_has(bufnr, namespace))
  if not extmarks_placed then
    local diags = rvim_diag.diag_get(bufnr, { namespace = namespace }, false, false)
    place_stored_extmarks(bufnr, namespace, ns.user_data.location_ns, diags)
  end
  M.show(namespace, bufnr, nil, nil)
  fire_diag_changed(bufnr, namespace, nil)
  return true
end

--- The namespace metadata, with a namespace for the extmarks at the diagnostic positions.
local function get_located_namespace(namespace)
  local ns = M.get_namespace(namespace)
  if not ns.user_data.location_ns then
    ns.user_data.location_ns =
      api.nvim_create_namespace(string.format('nvim.%s.diagnostic', ns.name))
  end
  return ns
end

--- Sets diagnostics in the native store. Returns false, with nothing changed, if it declines them.
local function set_native(namespace, bufnr, diagnostics, opts)
  if not is_native_buf(bufnr) or namespace % 1 ~= 0 then
    return false
  end
  local unpatched = api.nvim_buf_set_extmark == orig_set_extmark
    and api.nvim_buf_get_lines == orig_get_lines
  local location_ns --- @type integer?
  if api.nvim_buf_is_loaded(bufnr) then
    local has_ns, ns = pcall(get_located_namespace, namespace)
    if not has_ns then
      return false
    end
    location_ns = unpatched and ns.user_data.location_ns or nil
  end
  local ok, extmarks_placed, is_simple, ids, needs_convert = rvim_diag.diag_set(
    bufnr,
    namespace,
    location_ns,
    diagnostics,
    true,
    location_ns and function()
      api.nvim_buf_clear_namespace(bufnr, location_ns, 0, -1)
    end
  )
  if not ok then
    return false
  end
  drop_lua_list(bufnr, namespace)
  mark_diag_ns(bufnr, namespace, next(diagnostics) == nil)

  if not location_ns then
    local lists = diag_unloaded_lists[bufnr] or {}
    diag_unloaded_lists[bufnr] = lists
    lists[namespace] = diagnostics
    once_buf_loaded(bufnr, function()
      location_ns = get_located_namespace(namespace).user_data.location_ns
      api.nvim_buf_clear_namespace(bufnr, location_ns, 0, -1)
      if lists[namespace] == diagnostics then
        lists[namespace] = nil
        place_stored_extmarks(bufnr, namespace, location_ns, diagnostics)
      else -- No longer the list of the namespace, but nvim places it all the same.
        place_diag_extmarks_lua(bufnr, location_ns, diagnostics, {})
      end
    end)
  elseif not extmarks_placed then
    place_stored_extmarks(bufnr, namespace, location_ns, diagnostics)
  elseif is_simple and ids then
    set_diag_template(
      bufnr,
      namespace,
      { kind = 'plain', src = diagnostics, ids = ids, bufnr = bufnr, ns = namespace }
    )
  end

  M.show(namespace, bufnr, nil, opts)

  -- Lua-owned values may not convert to API objects; convert like upstream so the
  -- same `Invalid 'data'` error surfaces.
  fire_diag_changed(bufnr, namespace, diagnostics, needs_convert)
  return true
end

--- Set diagnostics for the given namespace and buffer.
---
---@param namespace integer The diagnostic namespace
---@param bufnr integer Buffer number
---@param diagnostics vim.Diagnostic.Set[]
---@param opts? vim.diagnostic.Opts Display options to pass to |vim.diagnostic.show()|
function M.set(namespace, bufnr, diagnostics, opts)
  vim.validate('namespace', namespace, 'number')
  vim.validate('bufnr', bufnr, 'number')
  vim.validate('diagnostics', diagnostics, vim.islist, 'a list of diagnostics')
  vim.validate('opts', opts, 'table', true)

  bufnr = vim._resolve_bufnr(bufnr)

  if set_native(namespace, bufnr, diagnostics, opts) then
    return
  end

  for _, diagnostic in ipairs(diagnostics) do
    norm_diag(bufnr, namespace, diagnostic)
  end

  --- @cast diagnostics vim.Diagnostic[]

  diagnostic_cache[bufnr][namespace] = diagnostics
  if vim.tbl_isempty(diagnostics) then
    drop_lua_list(bufnr, namespace)
  end
  if rvim_diag then
    if bufnr % 1 == 0 and namespace % 1 == 0 then
      rvim_diag.diag_clear(bufnr, namespace)
    end
  end
  mark_diag_ns(bufnr, namespace, next(diagnostics) == nil)

  -- Compute positions, set them as extmarks, and store in diagnostic._extmark_id
  -- (used by get_logical_pos to adjust positions).
  once_buf_loaded(bufnr, function()
    local ns = M.get_namespace(namespace)

    if not ns.user_data.location_ns then
      ns.user_data.location_ns =
        api.nvim_create_namespace(string.format('nvim.%s.diagnostic', ns.name))
    end

    api.nvim_buf_clear_namespace(bufnr, ns.user_data.location_ns, 0, -1)

    local lines = api.nvim_buf_get_lines(bufnr, 0, -1, true)
    local extmark_opts = { end_row = 0, end_col = 0, invalidate = true }
    -- set extmarks at diagnostic locations to preserve logical positions despite text changes
    for _, diagnostic in ipairs(diagnostics) do
      local last_row = #lines - 1
      local row = math.max(0, math.min(diagnostic.lnum, last_row))
      local row_len = #lines[row + 1]
      local col = math.max(0, math.min(diagnostic.col, row_len - 1))

      local end_row = math.max(0, math.min(diagnostic.end_lnum or row, last_row))
      local end_row_len = #lines[end_row + 1]
      local end_col = math.max(0, math.min(diagnostic.end_col or col, end_row_len))

      if end_row == row then
        -- avoid starting an extmark beyond end of the line
        if end_col == col then
          end_col = math.min(end_col + 1, end_row_len)
        end
      else
        -- avoid ending an extmark before start of the line
        if end_col == 0 then
          end_row = end_row - 1

          local end_line = lines[end_row + 1]

          if not end_line then
            error(
              'Failed to adjust diagnostic position to the end of a previous line. #lines in a buffer: '
                .. #lines
                .. ', lnum: '
                .. diagnostic.lnum
                .. ', col: '
                .. diagnostic.col
                .. ', end_lnum: '
                .. diagnostic.end_lnum
                .. ', end_col: '
                .. diagnostic.end_col
            )
          end

          end_col = #end_line
        end
      end

      extmark_opts.end_row = end_row
      extmark_opts.end_col = end_col
      diagnostic._extmark_id =
        api.nvim_buf_set_extmark(bufnr, ns.user_data.location_ns, row, col, extmark_opts)
    end
  end)

  M.show(namespace, bufnr, nil, opts)

  if
    api.nvim_exec_autocmds == orig_exec_autocmds
    and api.nvim_get_autocmds == orig_get_autocmds
  then
    local aus = orig_get_autocmds({ event = 'DiagnosticChanged' })
    if #aus == 0 or (#aus == 1 and aus[1].id == status_autocmd_id) then
      orig_exec_autocmds('DiagnosticChanged', {
        modeline = false,
        buf = bufnr,
      })
      return
    end
  end
  api.nvim_exec_autocmds('DiagnosticChanged', {
    modeline = false,
    buf = bufnr,
    -- TODO(lewis6991): should this be deepcopy()'d like they are in vim.diagnostic.get()
    data = { diagnostics = diagnostics },
  })
end

--- Get namespace metadata.
---
---@param namespace integer Diagnostic namespace
---@return vim.diagnostic.NS : Namespace metadata
function M.get_namespace(namespace)
  vim.validate('namespace', namespace, 'number')
  if not all_namespaces[namespace] then
    local name --- @type string?
    for k, v in pairs(api.nvim_get_namespaces()) do
      if namespace == v then
        name = k
        break
      end
    end

    assert(name, 'namespace does not exist or is anonymous')

    all_namespaces[namespace] = {
      name = name,
      opts = {},
      user_data = {},
    }
  end
  return all_namespaces[namespace]
end

--- Get current diagnostic namespaces.
---
---@return table<integer,vim.diagnostic.NS> : List of active diagnostic namespaces |vim.diagnostic|.
function M.get_namespaces()
  return vim.deepcopy(all_namespaces, true)
end

--- Get current diagnostics.
---
--- Modifying diagnostics in the returned table has no effect.
--- To set diagnostics in a buffer, use |vim.diagnostic.set()|.
---
---@param bufnr integer? Buffer number to get diagnostics from. Use 0 for
---                      current buffer or nil for all buffers.
---@param opts? vim.diagnostic.GetOpts
---@return vim.Diagnostic[] : Fields `bufnr`, `end_lnum`, `end_col`, and `severity`
---                           are guaranteed to be present.
function M.get(bufnr, opts)
  vim.validate('bufnr', bufnr, 'number', true)
  vim.validate('opts', opts, 'table', true)

  if is_native_query(bufnr) then
    local resolved = bufnr and vim._resolve_bufnr(bufnr)
    if
      resolved
      and (
        opts == nil
        or (opts.lnum == nil and opts.severity == nil and opts.enabled == nil)
      )
    then
      local ns_opt = opts and opts.namespace or nil
      if type(ns_opt) == 'number' then
        local bt = diag_templates[resolved]
        local tmpl = bt and bt[ns_opt] or nil
        if tmpl then
          return clone_template(tmpl)
        elseif not rvim_diag.diag_has(resolved, ns_opt) then
          visit_buffer(resolved)
          return {}
        end
      elseif ns_opt == nil then
        local keys = visit_buffer(resolved)
        local first_ns = next(keys)
        if first_ns == nil then
          return {}
        elseif next(keys, first_ns) == nil then
          local bt = diag_templates[resolved]
          local tmpl = bt and bt[first_ns] or nil
          if tmpl then
            return clone_template(tmpl)
          end
        end
      end
    end
    local result = diag_get_ordered(resolved, opts, false, true)
    if result then
      if resolved and not diag_ns_keys[resolved] then
        visit_queried(resolved, opts)
      end
      return result
    end
  end

  local diags = get_diagnostics(bufnr, opts, false)
  local NIL = vim.NIL
  for i = 1, #diags do
    local d = diags[i]
    local copy = table_new(0, 12)
    for k, v in pairs(d) do
      local kt = type(k)
      local nk = (kt == 'table' or kt == 'userdata' or kt == 'thread') and vim.deepcopy(k, true) or k
      local vt = type(v)
      if vt == 'table' then
        copy[nk] = vim.deepcopy(v, true)
      elseif vt == 'userdata' or vt == 'thread' then
        if v == NIL then
          copy[nk] = NIL
        else
          error('Cannot deepcopy object of type ' .. vt)
        end
      else
        copy[nk] = v
      end
    end
    local mt = getmetatable(d)
    if mt ~= nil then
      setmetatable(copy, mt)
    end
    diags[i] = copy
  end
  return diags
end

--- Get current diagnostics count.
---
---@param bufnr? integer Buffer number to get diagnostics from. Use 0 for
---                      current buffer or nil for all buffers.
---@param opts? vim.diagnostic.GetOpts
---@return table<integer, integer> : Table with actually present severity values as keys
---                (see |diagnostic-severity|) and integer counts as values.
function M.count(bufnr, opts)
  vim.validate('bufnr', bufnr, 'number', true)
  vim.validate('opts', opts, 'table', true)

  if is_native_query(bufnr) then
    local resolved = bufnr and vim._resolve_bufnr(bufnr)
    local count = diag_count_ordered(resolved, opts)
    if count then
      if resolved and not diag_ns_keys[resolved] then
        visit_queried(resolved, opts)
      end
      return count
    end
  end

  local diagnostics = get_diagnostics(bufnr, opts, false)
  local count = {} --- @type table<integer,integer>
  for _, d in ipairs(diagnostics) do
    count[d.severity] = (count[d.severity] or 0) + 1
  end
  return count
end

--- Get the previous diagnostic closest to the cursor position.
---
---@param opts? vim.diagnostic.JumpOpts
---@return vim.Diagnostic? : Previous diagnostic
function M.get_prev(opts)
  return next_diagnostic(false, opts, false)
end

--- Return the position of the previous diagnostic in the current buffer.
---
---@param opts? vim.diagnostic.JumpOpts
---@return table|false: Previous diagnostic position as a `(row, col)` tuple
---                     or `false` if there is no prior diagnostic.
---@deprecated
function M.get_prev_pos(opts)
  vim.deprecate(
    'vim.diagnostic.get_prev_pos()',
    'access the lnum and col fields from get_prev() instead',
    '0.13'
  )
  local prev = M.get_prev(opts)
  if not prev then
    return false
  end

  return { prev.lnum, prev.col }
end

--- Move to the previous diagnostic in the current buffer.
---@param opts? vim.diagnostic.JumpOpts
---@deprecated
function M.goto_prev(opts)
  vim.deprecate('vim.diagnostic.goto_prev()', 'vim.diagnostic.jump()', '0.13')
  opts = opts or {}

  opts.float = if_nil(opts.float, true) ---@diagnostic disable-line

  goto_diagnostic(M.get_prev(opts), opts)
end

--- Get the next diagnostic closest to the cursor position.
---
---@param opts? vim.diagnostic.JumpOpts
---@return vim.Diagnostic? : Next diagnostic
function M.get_next(opts)
  return next_diagnostic(true, opts, false)
end

--- Return the position of the next diagnostic in the current buffer.
---
---@param opts? vim.diagnostic.JumpOpts
---@return table|false : Next diagnostic position as a `(row, col)` tuple or false if no next
---                      diagnostic.
---@deprecated
function M.get_next_pos(opts)
  vim.deprecate(
    'vim.diagnostic.get_next_pos()',
    'access the lnum and col fields from get_next() instead',
    '0.13'
  )
  local next = M.get_next(opts)
  if not next then
    return false
  end

  return { next.lnum, next.col }
end

--- A table with the following keys:
--- @class vim.diagnostic.GetOpts
---
--- Limit diagnostics to one or more namespaces.
--- @field namespace? integer[]|integer
---
--- Limit diagnostics to those spanning the specified line number.
--- @field lnum? integer
---
--- See |diagnostic-severity|.
--- @field severity? vim.diagnostic.SeverityFilter
---
--- Limit diagnostics to only enabled or disabled. If nil, enablement is ignored.
--- See |vim.diagnostic.enable()|
--- (default: `nil`)
--- @field enabled? boolean

--- Configuration table with the keys listed below. Some parameters can have their default values
--- changed with |vim.diagnostic.config()|.
--- @class vim.diagnostic.JumpOpts : vim.diagnostic.GetOpts
---
--- The diagnostic to jump to. Mutually exclusive with {count}, {namespace},
--- and {severity}.
--- @field diagnostic? vim.Diagnostic
---
--- The number of diagnostics to move by, starting from {pos}. A positive
--- integer moves forward by {count} diagnostics, while a negative integer moves
--- backward by {count} diagnostics. Mutually exclusive with {diagnostic}.
--- @field count? integer
---
--- Cursor position as a `(row, col)` tuple. See |nvim_win_get_cursor()|. Used
--- to find the nearest diagnostic when {count} is used. Only used when {count}
--- is non-nil. Default is the current cursor position.
--- @field pos? [integer,integer]
---
--- Whether to loop around file or not. Similar to 'wrapscan'.
--- (default: `true`)
--- @field wrap? boolean
---
--- See |diagnostic-severity|.
--- @field severity? vim.diagnostic.SeverityFilter
---
--- Go to the diagnostic with the highest severity.
--- (default: `false`)
--- @field package _highest? boolean
---
--- Optional callback invoked with the diagnostic that was jumped to.
--- @field on_jump? fun(diagnostic:vim.Diagnostic?, bufnr:integer)
---
--- Window ID
--- (default: `0`)
--- @field winid? integer

--- @nodoc
--- @class vim.diagnostic.JumpOpts1 : vim.diagnostic.JumpOpts
--- @field win_id? integer (deprecated) use winid
--- @field cursor_position? [integer, integer] (deprecated) use pos
--- @field float? table|boolean (deprecated) use on_jump

--- Move to a diagnostic.
---
--- @param opts vim.diagnostic.JumpOpts
--- @return vim.Diagnostic? # The diagnostic that was moved to.
function M.jump(opts)
  vim.validate('opts', opts, 'table')

  -- One of "diagnostic" or "count" must be provided
  assert(
    opts.diagnostic or opts.count,
    'One of "diagnostic" or "count" must be specified in the options to vim.diagnostic.jump()'
  )

  -- Apply configuration options from vim.diagnostic.config()
  opts = vim.tbl_deep_extend('keep', opts, global_diagnostic_options.jump)
  --- @cast opts vim.diagnostic.JumpOpts1

  if opts.diagnostic then
    goto_diagnostic(opts.diagnostic, opts)
    return opts.diagnostic
  end

  local count = opts.count
  if count == 0 then
    return nil
  end

  -- Support deprecated cursor_position alias
  if opts.cursor_position then
    vim.deprecate('opts.cursor_position', 'opts.pos', '0.13')
    opts.pos = opts.cursor_position
    opts.cursor_position = nil --- @diagnostic disable-line
  end

  local diag = nil
  while count ~= 0 do
    local next = next_diagnostic(count > 0, opts, true)
    if not next then
      break
    end

    -- Update cursor position
    opts.pos = { next.lnum + 1, next.col }

    if count > 0 then
      count = count - 1
    else
      count = count + 1
    end
    diag = next
  end

  goto_diagnostic(diag, opts)

  return diag
end

--- Move to the next diagnostic.
---
---@param opts? vim.diagnostic.JumpOpts
---@deprecated
function M.goto_next(opts)
  vim.deprecate('vim.diagnostic.goto_next()', 'vim.diagnostic.jump()', '0.13')
  opts = opts or {}
  opts.float = if_nil(opts.float, true) ---@diagnostic disable-line
  goto_diagnostic(M.get_next(opts), opts)
end

---@param autocmd_key string
---@param ns vim.diagnostic.NS
local function cleanup_show_autocmd(autocmd_key, ns)
  if ns.user_data[autocmd_key] then
    api.nvim_del_autocmd(ns.user_data[autocmd_key])

    ---@type integer?
    ns.user_data[autocmd_key] = nil
  end
end

---@param autocmd_key string
---@param ns vim.diagnostic.NS
---@param bufnr integer
---@param fn fun()
local function show_once_loaded(autocmd_key, ns, bufnr, fn)
  cleanup_show_autocmd(autocmd_key, ns)

  ---@type integer?
  ns.user_data[autocmd_key] = once_buf_loaded(bufnr, function()
    ---@type integer?
    ns.user_data[autocmd_key] = nil
    fn()
  end)
end

M.handlers.signs = {
  show = function(namespace, bufnr, diagnostics, opts)
    vim.validate('namespace', namespace, 'number')
    vim.validate('bufnr', bufnr, 'number')
    vim.validate('diagnostics', diagnostics, vim.islist, 'a list of diagnostics')
    vim.validate('opts', opts, 'table', true)
    vim.validate('opts.signs', (opts and opts or {}).signs, 'table', true)

    bufnr = vim._resolve_bufnr(bufnr)
    opts = opts or {}

    local ns = M.get_namespace(namespace)
    show_once_loaded('sign_show_autocmd', ns, bufnr, function()
      -- 10 is the default sign priority when none is explicitly specified
      local priority = opts.signs and opts.signs.priority or 10
      local get_priority = severity_to_extmark_priority(priority, opts)

      if not ns.user_data.sign_ns then
        ns.user_data.sign_ns =
          api.nvim_create_namespace(string.format('nvim.%s.diagnostic.signs', ns.name))
      end

      local text = {} ---@type table<vim.diagnostic.Severity|string, string>
      for k in pairs(M.severity) do
        if opts.signs.text and opts.signs.text[k] then
          text[k] = opts.signs.text[k]
        elseif type(k) == 'string' and not text[k] then
          text[k] = k:sub(1, 1):upper()
        end
      end

      local numhl = opts.signs.numhl or {}
      local linehl = opts.signs.linehl or {}

      local line_count = api.nvim_buf_line_count(bufnr)

      for _, diagnostic in ipairs(diagnostics) do
        if diagnostic.lnum <= line_count then
          api.nvim_buf_set_extmark(bufnr, ns.user_data.sign_ns, diagnostic.lnum, 0, {
            sign_text = text[diagnostic.severity] or text[M.severity[diagnostic.severity]] or 'U',
            sign_hl_group = sign_highlight_map[diagnostic.severity],
            number_hl_group = numhl[diagnostic.severity],
            line_hl_group = linehl[diagnostic.severity],
            priority = get_priority(diagnostic.severity),
          })
        end
      end
    end)
  end,

  --- @param namespace integer
  --- @param bufnr integer
  hide = function(namespace, bufnr)
    local ns = M.get_namespace(namespace)
    cleanup_show_autocmd('sign_show_autocmd', ns)
    if ns.user_data.sign_ns and api.nvim_buf_is_valid(bufnr) then
      api.nvim_buf_clear_namespace(bufnr, ns.user_data.sign_ns, 0, -1)
    end
  end,
}

M.handlers.underline = {
  show = function(namespace, bufnr, diagnostics, opts)
    vim.validate('namespace', namespace, 'number')
    vim.validate('bufnr', bufnr, 'number')
    vim.validate('diagnostics', diagnostics, vim.islist, 'a list of diagnostics')
    vim.validate('opts', opts, 'table', true)

    bufnr = vim._resolve_bufnr(bufnr)
    opts = opts or {}

    local ns = M.get_namespace(namespace)
    show_once_loaded('underline_show_autocmd', ns, bufnr, function()
      if not ns.user_data.underline_ns then
        ns.user_data.underline_ns =
          api.nvim_create_namespace(string.format('nvim.%s.diagnostic.underline', ns.name))
      end

      local underline_ns = ns.user_data.underline_ns
      local get_priority = severity_to_extmark_priority(vim.hl.priorities.diagnostics, opts)
      local can_fast_range = is_orig_hl_range()
      local reuse_opts = api.nvim_buf_set_extmark == orig_set_extmark
      local extmark_opts = reuse_opts
          and { hl_group = '', end_row = 0, end_col = 0, priority = 0, strict = false }
        or nil

      local buf_line_count = api.nvim_buf_line_count(bufnr)
      local no_tags = {}
      local batch_lines
      local batch_min_lnum
      local batch_max_lnum
      if api.nvim_buf_get_lines == orig_get_lines and #diagnostics > 1 and buf_line_count > 0 then
        local min_lnum = math.huge
        local max_lnum = -1
        for _, diagnostic in ipairs(diagnostics) do
          if diagnostic.bufnr == bufnr then
            local dlnum = diagnostic.lnum
            if dlnum >= 0 and dlnum < buf_line_count then
              if dlnum < min_lnum then
                min_lnum = dlnum
              end
              if dlnum > max_lnum then
                max_lnum = dlnum
              end
            end
          end
        end
        if max_lnum >= min_lnum and (max_lnum - min_lnum) <= 20000 then
          batch_lines = api.nvim_buf_get_lines(bufnr, min_lnum, max_lnum + 1, true)
          batch_min_lnum = min_lnum
          batch_max_lnum = max_lnum
        end
      end

      local function apply_underline(
        higroup,
        lnum,
        start_col,
        end_lnum,
        end_col,
        priority,
        use_fast
      )
        if use_fast then
          if extmark_opts then
            extmark_opts.hl_group = higroup
            extmark_opts.end_row = lnum
            extmark_opts.end_col = end_col
            extmark_opts.priority = priority
            api.nvim_buf_set_extmark(bufnr, underline_ns, lnum, start_col, extmark_opts)
          else
            api.nvim_buf_set_extmark(bufnr, underline_ns, lnum, start_col, {
              hl_group = higroup,
              end_row = lnum,
              end_col = end_col,
              priority = priority,
              strict = false,
            })
          end
        else
          vim.hl.range(
            bufnr,
            underline_ns,
            higroup,
            { lnum, start_col },
            { end_lnum, end_col },
            { priority = priority }
          )
        end
      end

      for _, diagnostic in ipairs(diagnostics) do
        local lnum = diagnostic.lnum
        local lines, line_idx = batch_lines, 0
        if
          batch_lines
          and diagnostic.bufnr == bufnr
          and lnum >= batch_min_lnum
          and lnum <= batch_max_lnum
        then
          line_idx = lnum - batch_min_lnum + 1
        else
          lines = api.nvim_buf_get_lines(diagnostic.bufnr, lnum, lnum + 1, true)
          line_idx = 1
        end

        local hl = underline_highlight_map[diagnostic.severity]
        local tags = diagnostic._tags or no_tags
        -- Without a highlight group nvim looks at nothing below, so nothing below may raise.
        if hl or tags.unnecessary or tags.deprecated then
          -- Not the length of a local: the error for a missing line would name it, and nvim's does not.
          local line_len = #lines[line_idx]
          local line = lines[line_idx]
          local start_col = math.min(diagnostic.col, line_len - 1)
          local end_lnum = diagnostic.end_lnum
          local end_col = diagnostic.end_col
          local priority = get_priority(diagnostic.severity)
          local use_fast = can_fast_range
            and diagnostic.bufnr == bufnr
            and lnum == end_lnum
            and lnum >= 0
            and lnum < buf_line_count
            and line_len > 0
            and start_col >= 0
            and end_col > start_col
            and end_col <= line_len
            and string.byte(line, start_col + 1) < 128
            and (end_col == line_len or string.byte(line, end_col + 1) < 128)

          if hl then
            apply_underline(hl, lnum, start_col, end_lnum, end_col, priority, use_fast)
          end
          if tags.unnecessary then
            hl = 'DiagnosticUnnecessary'
            apply_underline(hl, lnum, start_col, end_lnum, end_col, priority, use_fast)
          end
          if tags.deprecated then
            hl = 'DiagnosticDeprecated'
            apply_underline(hl, lnum, start_col, end_lnum, end_col, priority, use_fast)
          end
        end
      end
      save_extmarks(underline_ns, bufnr)
    end)
  end,
  hide = function(namespace, bufnr)
    local ns = M.get_namespace(namespace)
    cleanup_show_autocmd('underline_show_autocmd', ns)
    if ns.user_data.underline_ns then
      diagnostic_cache_extmarks[bufnr][ns.user_data.underline_ns] = {}
      if api.nvim_buf_is_valid(bufnr) then
        api.nvim_buf_clear_namespace(bufnr, ns.user_data.underline_ns, 0, -1)
      end
    end
  end,
}

--- @param namespace integer
--- @param bufnr integer
--- @param diagnostics table<integer, vim.Diagnostic[]>
--- @param opts vim.diagnostic.Opts.VirtualText
local chunk_keep_virt_text = false

local function render_virtual_text(namespace, bufnr, diagnostics, opts)
  local lnum = api.nvim_win_get_cursor(0)[1] - 1
  local buf_len = api.nvim_buf_line_count(bufnr)
  if not chunk_keep_virt_text then
    api.nvim_buf_clear_namespace(bufnr, namespace, 0, -1)
  end

  local function should_render(line)
    if
      (line >= buf_len)
      or (opts.current_line == true and line ~= lnum)
      or (opts.current_line == false and line == lnum)
    then
      return false
    end

    return true
  end

  for line, line_diagnostics in pairs(diagnostics) do
    if should_render(line) then
      local virt_texts = M._get_virt_text_chunks(line_diagnostics, opts)
      if virt_texts then
        api.nvim_buf_set_extmark(bufnr, namespace, line, 0, {
          hl_mode = opts.hl_mode or 'combine',
          virt_text = virt_texts,
          virt_text_pos = opts.virt_text_pos,
          virt_text_hide = opts.virt_text_hide,
          virt_text_win_col = opts.virt_text_win_col,
        })
      end
    end
  end
end

M.handlers.virtual_text = {
  show = function(namespace, bufnr, diagnostics, opts)
    vim.validate('namespace', namespace, 'number')
    vim.validate('bufnr', bufnr, 'number')
    vim.validate('diagnostics', diagnostics, vim.islist, 'a list of diagnostics')
    vim.validate('opts', opts, 'table', true)

    bufnr = vim._resolve_bufnr(bufnr)
    opts = opts or {}

    local ns = M.get_namespace(namespace)
    show_once_loaded('virtual_text_show_autocmd', ns, bufnr, function()
      if opts.virtual_text then
        if opts.virtual_text.format then
          diagnostics = reformat_diagnostics(opts.virtual_text.format, diagnostics)
        end
        if
          opts.virtual_text.source
          and (opts.virtual_text.source ~= 'if_many' or count_sources(bufnr) > 1)
        then
          diagnostics = prefix_source(diagnostics)
        end
      end

      if not ns.user_data.virt_text_ns then
        ns.user_data.virt_text_ns =
          api.nvim_create_namespace(string.format('nvim.%s.diagnostic.virtual_text', ns.name))
      end
      if not ns.user_data.virt_text_augroup then
        ns.user_data.virt_text_augroup = api.nvim_create_augroup(
          string.format('nvim.%s.diagnostic.virt_text', ns.name),
          { clear = true }
        )
      end
      api.nvim_clear_autocmds({ group = ns.user_data.virt_text_augroup, buf = bufnr })

      local line_diagnostics = diagnostic_lines(diagnostics, true)

      if opts.virtual_text.current_line ~= nil then
        api.nvim_create_autocmd('CursorMoved', {
          buf = bufnr,
          group = ns.user_data.virt_text_augroup,
          callback = function()
            render_virtual_text(
              ns.user_data.virt_text_ns,
              bufnr,
              line_diagnostics,
              opts.virtual_text
            )
          end,
        })
      end

      render_virtual_text(ns.user_data.virt_text_ns, bufnr, line_diagnostics, opts.virtual_text)

      save_extmarks(ns.user_data.virt_text_ns, bufnr)
    end)
  end,
  hide = function(namespace, bufnr)
    local ns = M.get_namespace(namespace)
    cleanup_show_autocmd('virtual_text_show_autocmd', ns)
    if ns.user_data.virt_text_ns then
      diagnostic_cache_extmarks[bufnr][ns.user_data.virt_text_ns] = {}
      if api.nvim_buf_is_valid(bufnr) then
        api.nvim_buf_clear_namespace(bufnr, ns.user_data.virt_text_ns, 0, -1)
        api.nvim_clear_autocmds({ group = ns.user_data.virt_text_augroup, buf = bufnr })
      end
    end
  end,
}

--- Some characters (like tabs) take up more than one cell. Additionally, inline
--- virtual text can make the distance between 2 columns larger.
--- A diagnostic aligned under such characters needs to account for that and that
--- many spaces to its left.
--- @param bufnr integer
--- @param lnum integer
--- @param start_col integer
--- @param end_col integer
--- @return integer
local function distance_between_cols(bufnr, lnum, start_col, end_col)
  return api.nvim_buf_call(bufnr, function()
    local s = vim.fn.virtcol({ lnum + 1, start_col })
    local e = vim.fn.virtcol({ lnum + 1, end_col + 1 })
    return e - 1 - s
  end)
end

--- @param namespace integer
--- @param bufnr integer
--- @param diagnostics vim.Diagnostic[]
local function render_virtual_lines(namespace, bufnr, diagnostics)
  table.sort(diagnostics, function(d1, d2)
    return diagnostic_cmp(d1, d2, 'lnum', false)
  end)

  api.nvim_buf_clear_namespace(bufnr, namespace, 0, -1)

  if not next(diagnostics) then
    return
  end

  -- This loop reads each line, putting them into stacks with some extra data since
  -- rendering each line requires understanding what is beneath it.
  local ElementType = { Space = 1, Diagnostic = 2, Overlap = 3, Blank = 4 } ---@enum ElementType
  ---@type table<integer, [ElementType, string|vim.diagnostic.Severity|vim.Diagnostic][]>
  local line_stacks = {}
  local line_anchor = {} ---@type table<integer, integer>
  local prev_lnum = -1
  local prev_col = 0
  for _, diag in ipairs(diagnostics) do
    if not line_stacks[diag.lnum] then
      line_stacks[diag.lnum] = {}
    end

    local stack = line_stacks[diag.lnum]
    local end_lnum = diag.end_lnum or diag.lnum
    if not line_anchor[diag.lnum] or end_lnum > line_anchor[diag.lnum] then
      line_anchor[diag.lnum] = end_lnum
    end

    if diag.lnum ~= prev_lnum then
      table.insert(stack, {
        ElementType.Space,
        string.rep(' ', distance_between_cols(bufnr, diag.lnum, 0, diag.col)),
      })
    elseif diag.col ~= prev_col then
      table.insert(stack, {
        ElementType.Space,
        string.rep(
          ' ',
          -- +1 because indexing starts at 0 in one API but at 1 in the other.
          distance_between_cols(bufnr, diag.lnum, prev_col + 1, diag.col)
        ),
      })
    else
      table.insert(stack, { ElementType.Overlap, diag.severity })
    end

    if diag.message:find('^%s*$') then
      table.insert(stack, { ElementType.Blank, diag })
    else
      table.insert(stack, { ElementType.Diagnostic, diag })
    end

    prev_lnum, prev_col = diag.lnum, diag.col
  end

  local chars = {
    cross = '┼',
    horizontal = '─',
    horizontal_up = '┴',
    up_right = '└',
    vertical = '│',
    vertical_right = '├',
  }

  for lnum, stack in pairs(line_stacks) do
    local virt_lines = {}

    -- Note that we read in the order opposite to insertion.
    for i = #stack, 1, -1 do
      if stack[i][1] == ElementType.Diagnostic then
        local diagnostic = stack[i][2]
        local left = {} ---@type [string, string]
        local overlap = false
        local multi = false

        -- Iterate the stack for this line to find elements on the left.
        for j = 1, i - 1 do
          local type = stack[j][1]
          local data = stack[j][2]
          if type == ElementType.Space then
            if multi then
              ---@cast data string
              table.insert(left, {
                string.rep(chars.horizontal, data:len()),
                virtual_lines_highlight_map[diagnostic.severity],
              })
            else
              table.insert(left, { data, '' })
            end
          elseif type == ElementType.Diagnostic then
            -- If an overlap follows this line, don't add an extra column.
            if stack[j + 1][1] ~= ElementType.Overlap then
              table.insert(left, { chars.vertical, virtual_lines_highlight_map[data.severity] })
            end
            overlap = false
          elseif type == ElementType.Blank then
            if multi then
              table.insert(
                left,
                { chars.horizontal_up, virtual_lines_highlight_map[data.severity] }
              )
            else
              table.insert(left, { chars.up_right, virtual_lines_highlight_map[data.severity] })
            end
            multi = true
          elseif type == ElementType.Overlap then
            overlap = true
          end
        end

        local center_char ---@type string
        if overlap and multi then
          center_char = chars.cross
        elseif overlap then
          center_char = chars.vertical_right
        elseif multi then
          center_char = chars.horizontal_up
        else
          center_char = chars.up_right
        end
        local center = {
          {
            string.format('%s%s', center_char, string.rep(chars.horizontal, 4) .. ' '),
            virtual_lines_highlight_map[diagnostic.severity],
          },
        }

        -- We can draw on the left side if and only if:
        -- a. Is the last one stacked this line.
        -- b. Has enough space on the left.
        -- c. Is just one line.
        -- d. Is not an overlap.
        for msg_line in diagnostic.message:gmatch('([^\n]+)') do
          local vline = {}
          vim.list_extend(vline, left)
          vim.list_extend(vline, center)
          vim.list_extend(vline, { { msg_line, virtual_lines_highlight_map[diagnostic.severity] } })

          table.insert(virt_lines, vline)

          -- Special-case for continuation lines:
          if overlap then
            center = {
              { chars.vertical, virtual_lines_highlight_map[diagnostic.severity] },
              { '     ', '' },
            }
          else
            center = { { '      ', '' } }
          end
        end
      end
    end

    api.nvim_buf_set_extmark(bufnr, namespace, line_anchor[lnum] or lnum, 0, {
      virt_lines_overflow = 'scroll',
      virt_lines = virt_lines,
    })
  end
end

--- Default formatter for the virtual_lines handler.
--- @param diagnostic vim.Diagnostic
local function format_virtual_lines(diagnostic)
  if diagnostic.code then
    return string.format('%s: %s', diagnostic.code, diagnostic.message)
  else
    return diagnostic.message
  end
end

M.handlers.virtual_lines = {
  show = function(namespace, bufnr, diagnostics, opts)
    vim.validate('namespace', namespace, 'number')
    vim.validate('bufnr', bufnr, 'number')
    vim.validate('diagnostics', diagnostics, vim.islist, 'a list of diagnostics')
    vim.validate('opts', opts, 'table', true)

    bufnr = vim._resolve_bufnr(bufnr)
    opts = opts or {}

    local ns = M.get_namespace(namespace)
    show_once_loaded('virtual_lines_show_autocmd', ns, bufnr, function()
      if not ns.user_data.virt_lines_ns then
        ns.user_data.virt_lines_ns =
          api.nvim_create_namespace(string.format('nvim.%s.diagnostic.virtual_lines', ns.name))
      end
      if not ns.user_data.virt_lines_augroup then
        ns.user_data.virt_lines_augroup = api.nvim_create_augroup(
          string.format('nvim.%s.diagnostic.virt_lines', ns.name),
          { clear = true }
        )
      end

      api.nvim_clear_autocmds({ group = ns.user_data.virt_lines_augroup, buf = bufnr })

      diagnostics =
        reformat_diagnostics(opts.virtual_lines.format or format_virtual_lines, diagnostics)

      if opts.virtual_lines.current_line == true then
        -- Create a mapping from line -> diagnostics so that we can quickly get the
        -- diagnostics we need when the cursor line doesn't change.
        local line_diagnostics = diagnostic_lines(diagnostics, true)
        api.nvim_create_autocmd('CursorMoved', {
          buf = bufnr,
          group = ns.user_data.virt_lines_augroup,
          callback = function()
            render_virtual_lines(
              ns.user_data.virt_lines_ns,
              bufnr,
              diagnostics_at_cursor(line_diagnostics)
            )
          end,
        })
        -- Also show diagnostics for the current line before the first CursorMoved event.
        render_virtual_lines(
          ns.user_data.virt_lines_ns,
          bufnr,
          diagnostics_at_cursor(line_diagnostics)
        )
      else
        render_virtual_lines(ns.user_data.virt_lines_ns, bufnr, diagnostics)
      end

      save_extmarks(ns.user_data.virt_lines_ns, bufnr)
    end)
  end,
  hide = function(namespace, bufnr)
    local ns = M.get_namespace(namespace)
    cleanup_show_autocmd('virtual_lines_show_autocmd', ns)
    if ns.user_data.virt_lines_ns then
      diagnostic_cache_extmarks[bufnr][ns.user_data.virt_lines_ns] = {}
      if api.nvim_buf_is_valid(bufnr) then
        api.nvim_buf_clear_namespace(bufnr, ns.user_data.virt_lines_ns, 0, -1)
        api.nvim_clear_autocmds({ group = ns.user_data.virt_lines_augroup, buf = bufnr })
      end
    end
  end,
}

--- Get virtual text chunks to display using |nvim_buf_set_extmark()|.
---
--- Exported for backward compatibility with
--- vim.lsp.diagnostic.get_virtual_text_chunks_for_line(). When that function is eventually removed,
--- this can be made local.
--- @private
--- @param line_diags table<integer,vim.Diagnostic>
--- @param opts vim.diagnostic.Opts.VirtualText
function M._get_virt_text_chunks(line_diags, opts)
  if #line_diags == 0 then
    return nil
  end

  opts = opts or {}
  local prefix = opts.prefix or '■'
  local suffix = opts.suffix or ''
  local spacing = opts.spacing or 4

  -- Create a little more space between virtual text and contents
  local virt_texts = { { string.rep(' ', spacing) } }

  for i = 1, #line_diags do
    local resolved_prefix = prefix
    if type(prefix) == 'function' then
      resolved_prefix = prefix(line_diags[i], i, #line_diags) or ''
    end
    table.insert(
      virt_texts,
      { resolved_prefix, virtual_text_highlight_map[line_diags[i].severity] }
    )
  end
  local last = line_diags[#line_diags]

  -- TODO(tjdevries): Allow different servers to be shown first somehow?
  -- TODO(tjdevries): Display server name associated with these?
  if last.message then
    if type(suffix) == 'function' then
      suffix = suffix(last) or ''
    end
    table.insert(virt_texts, {
      string.format(' %s%s', last.message:gsub('\r', ''):gsub('\n', '  '), suffix),
      virtual_text_highlight_map[last.severity],
    })

    return virt_texts
  end
end

--- Hide currently displayed diagnostics.
---
--- This only clears the decorations displayed in the buffer. Diagnostics can
--- be redisplayed with |vim.diagnostic.show()|. To completely remove
--- diagnostics, use |vim.diagnostic.reset()|.
---
--- To hide diagnostics and prevent them from re-displaying, use
--- |vim.diagnostic.enable()|.
---
---@param namespace integer? Diagnostic namespace. When omitted, hide
---                          diagnostics from all namespaces.
---@param bufnr integer? Buffer number, or 0 for current buffer. When
---                      omitted, hide diagnostics in all buffers.
local CHUNK_SHOW_THRESHOLD = 500
local CHUNK_VIEWPORT_MARGIN = 50
local CHUNK_SLICE_BUDGET_NS = 3000000
local CHUNK_BATCH_LINES = 64

local orig_ul_tbl = M.handlers.underline
local orig_ul_show = orig_ul_tbl.show
local orig_ul_hide = orig_ul_tbl.hide
local orig_signs_tbl = M.handlers.signs
local orig_signs_show = orig_signs_tbl.show
local orig_signs_hide = orig_signs_tbl.hide
local orig_vtext_tbl = M.handlers.virtual_text
local orig_vtext_show = orig_vtext_tbl.show
local orig_vtext_hide = orig_vtext_tbl.hide
local orig_vlines_tbl = M.handlers.virtual_lines
local orig_vlines_show = orig_vlines_tbl.show
local orig_vlines_hide = orig_vlines_tbl.hide
local diag_sync_apply_depth = 0

local function is_orig_ul_handler(h)
  return h == orig_ul_tbl and h.show == orig_ul_show and h.hide == orig_ul_hide
end

local function is_orig_signs_handler(h)
  return h == orig_signs_tbl and h.show == orig_signs_show and h.hide == orig_signs_hide
end

local function is_orig_vtext_handler(h)
  return h == orig_vtext_tbl and h.show == orig_vtext_show and h.hide == orig_vtext_hide
end

local function is_orig_vlines_handler(h)
  return h == orig_vlines_tbl and h.show == orig_vlines_show and h.hide == orig_vlines_hide
end

local function is_orig_builtin_handler(name, h)
  if name == 'underline' then
    return is_orig_ul_handler(h)
  elseif name == 'signs' then
    return is_orig_signs_handler(h)
  elseif name == 'virtual_text' then
    return is_orig_vtext_handler(h)
  elseif name == 'virtual_lines' then
    return is_orig_vlines_handler(h)
  end
  return false
end
local show_gen = {} ---@type table<integer, table<integer, integer>>
local pending_chunk_show = {} ---@type table<integer, table<integer, table>>
local pending_rust_show = {} ---@type table<integer, table<integer, table>>
local chunk_scroll_au_installed = false

local function cancel_chunk_show(bufnr, namespace)
  if bufnr ~= bufnr or namespace ~= namespace then
    return 0 -- NaN is no table key, and no buffer or namespace.
  end
  local bg = show_gen[bufnr]
  if not bg then
    bg = {}
    show_gen[bufnr] = bg
  end
  bg[namespace] = (bg[namespace] or 0) + 1
  local bp = pending_chunk_show[bufnr]
  if bp then
    bp[namespace] = nil
    if next(bp) == nil then
      pending_chunk_show[bufnr] = nil
    end
  end
  local br = pending_rust_show[bufnr]
  if br then
    br[namespace] = nil
    if next(br) == nil then
      pending_rust_show[bufnr] = nil
    end
  end
  return bg[namespace]
end

--- Depth of `live_reshow`: Rust bulk show reads live location extmarks only while > 0.
local diag_live_reshow_depth = 0

--- Re-runs `M.show` for deferred work interrupted by a buffer edit. Upstream renders every
--- item at show time and the edit then moves the marks, so the re-show must place items at the
--- live location-extmark positions instead of the stored `lnum`.
local function live_reshow(namespace, bufnr, opts_res)
  diag_live_reshow_depth = diag_live_reshow_depth + 1
  pcall(M.show, namespace, bufnr, nil, opts_res)
  diag_live_reshow_depth = diag_live_reshow_depth - 1
end

--- Restarts a pending Rust bulk job from row 0 at live positions after a buffer edit; rows
--- flushed before the edit no longer describe where their items are.
local function resync_rust_job(job, tick)
  job.tick = tick
  job.cursor_idx = 0
  job.flushed_ranges = {}
  job.rust_cfg.sync_extmarks = true
end

--- Re-buckets remaining unrendered off-screen diagnostics in a Lua chunk job using live
--- location-extmark rows without wiping already-rendered viewport extmarks.
local function rekey_chunk_job(job, tick)
  local new_by_line = {}
  local new_lines = {}
  local old_by_line = job.by_line
  local old_lines = job.lines
  for i = job.idx, #old_lines do
    local bucket = old_by_line[old_lines[i]]
    if bucket then
      for j = 1, #bucket do
        local d = bucket[j]
        local lnum = get_logical_pos(d)
        local nb = new_by_line[lnum]
        if not nb then
          nb = { d }
          new_by_line[lnum] = nb
          new_lines[#new_lines + 1] = lnum
        else
          nb[#nb + 1] = d
        end
      end
    end
  end
  job.by_line = new_by_line
  job.lines = new_lines
  job.idx = 1
  job.tick = tick
end

local function collect_buf_viewport_ranges(bufnr)
  local ranges = {}
  for _, win in ipairs(api.nvim_list_wins()) do
    if api.nvim_win_is_valid(win) and api.nvim_win_get_buf(win) == bufnr then
      -- Not line('w0', win): it scrolls a window whose cursor is off its screen.
      local info = vim.fn.getwininfo(win)[1]
      local top = math.max(0, info.topline - 1 - CHUNK_VIEWPORT_MARGIN)
      local bot = info.botline - 1 + CHUNK_VIEWPORT_MARGIN
      ranges[#ranges + 1] = { top, bot }
    end
  end
  return ranges
end

local function lnum_in_ranges(lnum, ranges)
  for i = 1, #ranges do
    local r = ranges[i]
    if lnum >= r[1] and lnum <= r[2] then
      return true
    end
  end
  return false
end

local function apply_chunk_handlers(namespace, bufnr, chunk, active_handlers, opts_res)
  if #chunk == 0 then
    return
  end
  local prev_keep = chunk_keep_virt_text
  chunk_keep_virt_text = true
  local ok, err = pcall(function()
    for i = 1, #active_handlers do
      local entry = active_handlers[i]
      local filtered = filter_by_severity(opts_res[entry.name].severity, chunk)
      if #filtered > 0 then
        entry.handler.show(namespace, bufnr, filtered, opts_res)
      end
    end
  end)
  chunk_keep_virt_text = prev_keep
  if not ok then
    error(err)
  end
end

local function severity_mask_for_filter(sev_opt)
  if not sev_opt then
    return 30 -- bits 1..4 (0b11110)
  end
  local pred = severity_predicate(sev_opt)
  local mask = 0
  for sev = 1, 4 do
    if pred({ severity = sev }) then
      mask = bit.bor(mask, bit.lshift(1, sev))
    end
  end
  return mask
end

local function build_rust_show_cfg(namespace, bufnr, opts_res, want_ul, want_signs)
  local ns = M.get_namespace(namespace)
  local cfg = {}
  cfg.location_ns = ns.user_data.location_ns
  cfg.sync_extmarks = diag_live_reshow_depth > 0
  if opts_res.severity_sort then
    if type(opts_res.severity_sort) == 'table' and opts_res.severity_sort.reverse then
      cfg.severity_sort = 2
    else
      cfg.severity_sort = 1
    end
  else
    cfg.severity_sort = 0
  end
  if want_ul then
    if not ns.user_data.underline_ns then
      ns.user_data.underline_ns =
        api.nvim_create_namespace(string.format('nvim.%s.diagnostic.underline', ns.name))
    end
    local get_prio = severity_to_extmark_priority(vim.hl.priorities.diagnostics, opts_res)
    local ul_hl = {}
    local ul_prio = {}
    for sev = 1, 4 do
      ul_hl[sev] = underline_highlight_map[sev] or ''
      ul_prio[sev] = get_prio(sev)
    end
    cfg.ul_ns = ns.user_data.underline_ns
    cfg.ul_sev_mask = severity_mask_for_filter(
      type(opts_res.underline) == 'table' and opts_res.underline.severity or nil
    )
    cfg.ul_hl = ul_hl
    cfg.ul_prio = ul_prio
  end
  if want_signs then
    if not ns.user_data.sign_ns then
      ns.user_data.sign_ns =
        api.nvim_create_namespace(string.format('nvim.%s.diagnostic.signs', ns.name))
    end
    local sign_opts = type(opts_res.signs) == 'table' and opts_res.signs or {}
    local base_prio = sign_opts.priority or 10
    local get_prio = severity_to_extmark_priority(base_prio, opts_res)
    local text_map = {}
    for k in pairs(M.severity) do
      if sign_opts.text and sign_opts.text[k] then
        text_map[k] = sign_opts.text[k]
      elseif type(k) == 'string' and not text_map[k] then
        text_map[k] = k:sub(1, 1):upper()
      end
    end
    local numhl = sign_opts.numhl or {}
    local linehl = sign_opts.linehl or {}
    local sign_text = {}
    local sign_hl = {}
    local sign_numhl = {}
    local sign_linehl = {}
    local sign_prio = {}
    for sev = 1, 4 do
      sign_text[sev] = text_map[sev] or text_map[M.severity[sev]] or 'U'
      sign_hl[sev] = sign_highlight_map[sev] or ''
      sign_numhl[sev] = numhl[sev] or ''
      sign_linehl[sev] = linehl[sev] or ''
      sign_prio[sev] = get_prio(sev)
    end
    cfg.sign_ns = ns.user_data.sign_ns
    cfg.sign_sev_mask = severity_mask_for_filter(sign_opts.severity)
    cfg.sign_text = sign_text
    cfg.sign_hl = sign_hl
    cfg.sign_numhl = sign_numhl
    cfg.sign_linehl = sign_linehl
    cfg.sign_prio = sign_prio
  end
  return cfg
end

local function flush_rust_show_ranges(bufnr, ranges)
  local br = pending_rust_show[bufnr]
  if not br then
    return
  end
  local cur_tick = api.nvim_buf_get_changedtick(bufnr)
  for namespace, job in pairs(br) do
    local bg = show_gen[bufnr]
    if not bg or bg[namespace] ~= job.gen then
      br[namespace] = nil
    else
      if job.tick and job.tick ~= cur_tick then
        resync_rust_job(job, cur_tick)
      end
      local ok = rvim_diag.diag_show_bulk(
        bufnr,
        namespace,
        job.rust_cfg,
        3,
        job.cursor_idx,
        0,
        ranges,
        job.flushed_ranges
      )
      if ok then
        for i = 1, #ranges do
          job.flushed_ranges[#job.flushed_ranges + 1] = ranges[i]
        end
      else
        local fallback_gen = cancel_chunk_show(bufnr, namespace)
        vim.schedule(function()
          local cur_bg = show_gen[bufnr]
          if
            not cur_bg
            or cur_bg[namespace] ~= fallback_gen
            or not api.nvim_buf_is_valid(bufnr)
          then
            return
          end
          diag_sync_apply_depth = diag_sync_apply_depth + 1
          pcall(M.show, namespace, bufnr, nil, job.opts_res)
          diag_sync_apply_depth = diag_sync_apply_depth - 1
        end)
      end
    end
  end
  if next(br) == nil then
    pending_rust_show[bufnr] = nil
  end
end

local function flush_visible_pending_for_buf(bufnr)
  local bp = pending_chunk_show[bufnr]
  local br = pending_rust_show[bufnr]
  if (not bp and not br) or not api.nvim_buf_is_valid(bufnr) then
    return
  end
  local ranges = collect_buf_viewport_ranges(bufnr)
  if #ranges == 0 then
    return
  end
  if br then
    flush_rust_show_ranges(bufnr, ranges)
  end
  if not bp then
    return
  end
  local cur_tick = api.nvim_buf_get_changedtick(bufnr)
  for namespace, job in pairs(bp) do
    local bg = show_gen[bufnr]
    if not bg or bg[namespace] ~= job.gen then
      bp[namespace] = nil
    else
      if job.tick and job.tick ~= cur_tick then
        rekey_chunk_job(job, cur_tick)
      end
      local by_line = job.by_line
      local vis_chunk = {}
      local lines = job.lines
      local idx = job.idx
      while idx <= #lines do
        local lnum = lines[idx]
        local bucket = by_line[lnum]
        if bucket and lnum_in_ranges(lnum, ranges) then
          by_line[lnum] = nil
          for j = 1, #bucket do
            vis_chunk[#vis_chunk + 1] = bucket[j]
          end
        end
        idx = idx + 1
      end
      if #vis_chunk > 0 then
        apply_chunk_handlers(namespace, bufnr, vis_chunk, job.active_handlers, job.opts_res)
      end
    end
  end
  if next(bp) == nil then
    pending_chunk_show[bufnr] = nil
  end
end

local function ensure_chunk_scroll_autocmd()
  if chunk_scroll_au_installed then
    return
  end
  chunk_scroll_au_installed = true
  api.nvim_create_autocmd('WinScrolled', {
    group = api.nvim_create_augroup('nvim.diagnostic.chunk_show', { clear = true }),
    callback = function()
      local bufnr = api.nvim_get_current_buf()
      if pending_chunk_show[bufnr] or pending_rust_show[bufnr] then
        flush_visible_pending_for_buf(bufnr)
      end
    end,
  })
  local chunk_decor_ns = api.nvim_create_namespace('nvim.diagnostic.chunk_show.decor')
  api.nvim_set_decoration_provider(chunk_decor_ns, {
    on_win = function(_, _, bufnr, topline, botline)
      local bp = pending_chunk_show[bufnr]
      local br = pending_rust_show[bufnr]
      if not bp and not br then
        return false
      end
      local ranges = { { math.max(0, topline - CHUNK_VIEWPORT_MARGIN), botline + CHUNK_VIEWPORT_MARGIN } }
      if br then
        flush_rust_show_ranges(bufnr, ranges)
      end
      if not bp then
        return false
      end
      local cur_tick = api.nvim_buf_get_changedtick(bufnr)
      for namespace, job in pairs(bp) do
        local bg = show_gen[bufnr]
        if not bg or bg[namespace] ~= job.gen then
          bp[namespace] = nil
        else
          if job.tick and job.tick ~= cur_tick then
            rekey_chunk_job(job, cur_tick)
          end
          local by_line = job.by_line
          local vis_chunk = {}
          local lines = job.lines
          local idx = job.idx
          while idx <= #lines do
            local lnum = lines[idx]
            local bucket = by_line[lnum]
            if bucket and lnum_in_ranges(lnum, ranges) then
              by_line[lnum] = nil
              for j = 1, #bucket do
                vis_chunk[#vis_chunk + 1] = bucket[j]
              end
            end
            idx = idx + 1
          end
          if #vis_chunk > 0 then
            apply_chunk_handlers(namespace, bufnr, vis_chunk, job.active_handlers, job.opts_res)
          end
        end
      end
      if next(bp) == nil then
        pending_chunk_show[bufnr] = nil
      end
      return false
    end,
  })
end

local function schedule_chunk_slice(bufnr, namespace, job)
  vim.schedule(function()
    local bg = show_gen[bufnr]
    if not bg or bg[namespace] ~= job.gen or not api.nvim_buf_is_valid(bufnr) then
      local bp = pending_chunk_show[bufnr]
      if bp and bp[namespace] == job then
        bp[namespace] = nil
        if next(bp) == nil then
          pending_chunk_show[bufnr] = nil
        end
      end
      return
    end
    if job.tick and api.nvim_buf_get_changedtick(bufnr) ~= job.tick then
      local cur_tick = api.nvim_buf_get_changedtick(bufnr)
      if job.rust_bulk then
        resync_rust_job(job, cur_tick)
      else
        rekey_chunk_job(job, cur_tick)
      end
    end
    if job.rust_bulk then
      local ok, done, next_idx = rvim_diag.diag_show_bulk(
        bufnr,
        namespace,
        job.rust_cfg,
        2,
        job.cursor_idx,
        CHUNK_SLICE_BUDGET_NS,
        job.flushed_ranges
      )
      if not ok then
        local br = pending_rust_show[bufnr]
        if br and br[namespace] == job then
          br[namespace] = nil
          if next(br) == nil then
            pending_rust_show[bufnr] = nil
          end
        end
        diag_sync_apply_depth = diag_sync_apply_depth + 1
        pcall(M.show, namespace, bufnr, nil, job.opts_res)
        diag_sync_apply_depth = diag_sync_apply_depth - 1
        return
      end
      job.cursor_idx = next_idx
      if not done then
        schedule_chunk_slice(bufnr, namespace, job)
      else
        local br = pending_rust_show[bufnr]
        if br and br[namespace] == job then
          br[namespace] = nil
          if next(br) == nil then
            pending_rust_show[bufnr] = nil
          end
        end
      end
      return
    end
    local hrtime = vim.uv.hrtime
    local t0 = hrtime()
    local lines = job.lines
    local by_line = job.by_line
    local total = #lines
    while job.idx <= total do
      local batch = {}
      local processed_lines = 0
      while job.idx <= total and processed_lines < CHUNK_BATCH_LINES do
        local lnum = lines[job.idx]
        job.idx = job.idx + 1
        local bucket = by_line[lnum]
        if bucket then
          by_line[lnum] = nil
          for j = 1, #bucket do
            batch[#batch + 1] = bucket[j]
          end
          processed_lines = processed_lines + 1
        end
      end
      if #batch > 0 then
        apply_chunk_handlers(namespace, bufnr, batch, job.active_handlers, job.opts_res)
      end
      if hrtime() - t0 >= CHUNK_SLICE_BUDGET_NS then
        break
      end
    end
    if job.idx <= total then
      schedule_chunk_slice(bufnr, namespace, job)
    else
      local bp = pending_chunk_show[bufnr]
      if bp and bp[namespace] == job then
        bp[namespace] = nil
        if next(bp) == nil then
          pending_chunk_show[bufnr] = nil
        end
      end
    end
  end)
end

function M.hide(namespace, bufnr)
  vim.validate('namespace', namespace, 'number', true)
  vim.validate('bufnr', bufnr, 'number', true)

  local buffers = bufnr and { vim._resolve_bufnr(bufnr) } or vim.tbl_keys(diag_ns_keys)
  for _, iter_bufnr in ipairs(buffers) do
    local namespaces = namespace and { namespace } or vim.tbl_keys(visit_buffer(iter_bufnr))
    for _, iter_namespace in ipairs(namespaces) do
      cancel_chunk_show(iter_bufnr, iter_namespace)
      for _, handler in pairs(M.handlers) do
        if handler.hide then
          handler.hide(iter_namespace, iter_bufnr)
        end
      end
    end
  end
end

--- Check whether diagnostics are enabled.
---
--- @param filter vim.diagnostic.Filter?
--- @return boolean
--- @since 12
function M.is_enabled(filter)
  filter = filter or {}
  if filter.ns_id and M.get_namespace(filter.ns_id).disabled then
    return false
  elseif filter.bufnr == nil then
    -- See enable() logic.
    return vim.tbl_isempty(diagnostic_disabled) and not diagnostic_disabled[1]
  end

  local bufnr = vim._resolve_bufnr(filter.bufnr)
  if type(diagnostic_disabled[bufnr]) == 'table' then
    return not diagnostic_disabled[bufnr][filter.ns_id]
  end

  return diagnostic_disabled[bufnr] == nil
end

--- Display diagnostics for the given namespace and buffer.
---
---@param namespace integer? Diagnostic namespace. When omitted, show
---                          diagnostics from all namespaces.
---@param bufnr integer? Buffer number, or 0 for current buffer. When omitted, show
---                      diagnostics in all buffers.
---@param diagnostics vim.Diagnostic[]? The diagnostics to display. When omitted, use the
---                             saved diagnostics for the given namespace and
---                             buffer. This can be used to display a list of diagnostics
---                             without saving them or to display only a subset of
---                             diagnostics. May not be used when {namespace}
---                             or {bufnr} is nil.
---@param opts? vim.diagnostic.Opts Display options.
function M.show(namespace, bufnr, diagnostics, opts)
  vim.validate('namespace', namespace, 'number', true)
  vim.validate('bufnr', bufnr, 'number', true)
  vim.validate('diagnostics', diagnostics, vim.islist, true, 'a list of diagnostics')
  vim.validate('opts', opts, 'table', true)

  if not bufnr or not namespace then
    assert(not diagnostics, 'Cannot show diagnostics without a buffer and namespace')
    if not bufnr then
      for _, iter_bufnr in ipairs(vim.tbl_keys(diag_ns_keys)) do
        M.show(namespace, iter_bufnr, nil, opts)
      end
    else
      -- namespace is nil
      bufnr = vim._resolve_bufnr(bufnr)
      for _, iter_namespace in ipairs(vim.tbl_keys(visit_buffer(bufnr))) do
        M.show(iter_namespace, bufnr, nil, opts)
      end
    end
    return
  end

  if not M.is_enabled { bufnr = bufnr or 0, ns_id = namespace } then
    return
  end

  local resolved_bufnr = vim._resolve_bufnr(bufnr)
  local has_diags = diagnostics and not vim.tbl_isempty(diagnostics)
  if not diagnostics then
    local keys = diag_ns_keys[resolved_bufnr]
    has_diags = keys ~= nil and keys[namespace] ~= nil
  end

  if not has_diags then
    M.hide(namespace, bufnr)
    if not diagnostics then
      visit_buffer(resolved_bufnr)
    end
    return
  end

  local is_native = not diagnostics
    and next(diagnostic_cache) == nil
    and is_native_buf(resolved_bufnr)
  local opts_res = get_resolved_options(opts, namespace, bufnr)
  local has_handler = false
  for handler_name, handler in pairs(M.handlers) do
    if handler.show and opts_res[handler_name] then
      has_handler = true
      break
    end
  end
  if not has_handler then
    M.hide(namespace, bufnr)
    if opts_res.update_in_insert then
      clear_scheduled_display(namespace, bufnr)
      return
    elseif api.nvim_get_mode().mode:sub(1, 1) ~= 'i' then
      return
    end
  end

  if opts_res.update_in_insert then
    clear_scheduled_display(namespace, bufnr)
  else
    local mode = api.nvim_get_mode()
    if mode.mode:sub(1, 1) == 'i' then
      M.hide(namespace, bufnr)
      schedule_display(namespace, bufnr, opts_res)
      return
    end
  end

  local rust_handled = nil
  local did_hide = false
  if
    is_native
    and rvim_diag.diag_show_bulk
    and api.nvim_buf_is_loaded(resolved_bufnr)
    and api.nvim_buf_set_extmark == orig_set_extmark
    and api.nvim_buf_get_lines == orig_get_lines
    and is_orig_hl_range()
  then
    local want_ul = opts_res.underline and is_orig_ul_handler(M.handlers.underline)
    local want_signs = opts_res.signs and is_orig_signs_handler(M.handlers.signs)
    if want_ul or want_signs then
      local has_other = false
      for handler_name, handler in pairs(M.handlers) do
        if handler.show and opts_res[handler_name] then
          if
            not (want_ul and handler_name == 'underline')
            and not (want_signs and handler_name == 'signs')
          then
            has_other = true
            break
          end
        end
      end
      -- Hide any non-Rust handlers (e.g. virtual_text or custom handlers) synchronously.
      -- Rust `diag_show_bulk` itself clears `underline_ns` and `sign_ns` (viewport-first + sliced).
      cancel_chunk_show(resolved_bufnr, namespace)
      for handler_name, handler in pairs(M.handlers) do
        if
          handler.hide
          and not (want_ul and handler_name == 'underline')
          and not (want_signs and handler_name == 'signs')
        then
          handler.hide(namespace, resolved_bufnr)
        end
      end
      local ns_obj = M.get_namespace(namespace)
      if want_ul then
        cleanup_show_autocmd('underline_show_autocmd', ns_obj)
      end
      if want_signs then
        cleanup_show_autocmd('sign_show_autocmd', ns_obj)
      end
      did_hide = true

      local rust_cfg = build_rust_show_cfg(namespace, resolved_bufnr, opts_res, want_ul, want_signs)
      local ranges = (diag_sync_apply_depth == 0) and collect_buf_viewport_ranges(resolved_bufnr)
        or {}
      local use_vp = #ranges > 0
      local mode = use_vp and 1 or 0
      local ok, done, next_idx, has_offscreen = rvim_diag.diag_show_bulk(
        resolved_bufnr,
        namespace,
        rust_cfg,
        mode,
        0,
        CHUNK_SLICE_BUDGET_NS,
        ranges
      )
      if ok then
        local rust_gen = nil
        if not done and has_offscreen then
          rust_gen = cancel_chunk_show(resolved_bufnr, namespace)
          local flushed = {}
          for i = 1, #ranges do
            flushed[i] = ranges[i]
          end
          local job = {
            gen = rust_gen,
            tick = api.nvim_buf_get_changedtick(resolved_bufnr),
            rust_bulk = true,
            rust_cfg = rust_cfg,
            cursor_idx = next_idx,
            flushed_ranges = flushed,
            opts_res = opts_res,
          }
          local br = pending_rust_show[resolved_bufnr]
          if not br then
            br = {}
            pending_rust_show[resolved_bufnr] = br
          end
          br[namespace] = job
          ensure_chunk_scroll_autocmd()
          schedule_chunk_slice(resolved_bufnr, namespace, job)
        end
        if not has_other then
          return
        end
        rust_handled = { underline = want_ul, signs = want_signs, gen = rust_gen }
      else
        -- Fallback to full Lua path: clear underline/signs namespaces before falling through.
        if want_ul and M.handlers.underline.hide then
          M.handlers.underline.hide(namespace, resolved_bufnr)
        end
        if want_signs and M.handlers.signs.hide then
          M.handlers.signs.hide(namespace, resolved_bufnr)
        end
      end
    end
  end

  if not did_hide then
    M.hide(namespace, bufnr)
  end

  if not diagnostics and not api.nvim_buf_is_loaded(resolved_bufnr) then
    local lists = diag_unloaded_lists[resolved_bufnr]
    diagnostics = lists and lists[namespace] and vim.list_slice(lists[namespace])
  end
  diagnostics = diagnostics or get_diagnostics(bufnr, { namespace = namespace }, true)

  if vim.tbl_isempty(diagnostics) then
    return
  end

  if opts_res.severity_sort then
    if type(opts_res.severity_sort) == 'table' and opts_res.severity_sort.reverse then
      table.sort(diagnostics, function(a, b)
        return diagnostic_cmp(a, b, 'severity', false)
      end)
    else
      table.sort(diagnostics, function(a, b)
        return diagnostic_cmp(a, b, 'severity', true)
      end)
    end
  end

  local can_chunk = #diagnostics > CHUNK_SHOW_THRESHOLD
    and diag_sync_apply_depth == 0
    and api.nvim_buf_is_loaded(resolved_bufnr)
    and api.nvim_buf_set_extmark == orig_set_extmark

  local active_builtin = {}
  local active_custom = {}
  for handler_name, handler in pairs(M.handlers) do
    if handler.show and opts_res[handler_name] and not (rust_handled and rust_handled[handler_name]) then
      if
        can_chunk
        and is_orig_builtin_handler(handler_name, handler)
        and not (
          handler_name == 'virtual_text'
          and type(opts_res.virtual_text) == 'table'
          and opts_res.virtual_text.current_line ~= nil
        )
        and not (
          handler_name == 'virtual_lines'
          and type(opts_res.virtual_lines) == 'table'
          and opts_res.virtual_lines.current_line ~= nil
        )
      then
        active_builtin[#active_builtin + 1] = { name = handler_name, handler = handler }
      else
        active_custom[#active_custom + 1] = { name = handler_name, handler = handler }
      end
    end
  end

  -- Any custom or monkey-patched handlers always run synchronously.
  for i = 1, #active_custom do
    local entry = active_custom[i]
    local filtered = filter_by_severity(opts_res[entry.name].severity, diagnostics)
    entry.handler.show(namespace, bufnr, filtered, opts_res)
  end

  if #active_builtin > 0 then
    local ranges = collect_buf_viewport_ranges(resolved_bufnr)
    if #ranges > 0 then
      local vis_chunk = {}
      local by_line = {}
      local off_lines = {}
      local set_tick = diag_ns_keys[resolved_bufnr] and diag_ns_keys[resolved_bufnr][namespace]
      local cur_tick = api.nvim_buf_get_changedtick(resolved_bufnr)
      local use_live = set_tick ~= nil and cur_tick ~= set_tick
      for i = 1, #diagnostics do
        local d = diagnostics[i]
        -- Live positions only decide scheduling; handlers place marks themselves, so items
        -- on invalidated extmarks still render exactly as upstream.
        local lnum = use_live and get_logical_pos(d) or d.lnum
        if lnum_in_ranges(lnum, ranges) then
          vis_chunk[#vis_chunk + 1] = d
        else
          local bucket = by_line[lnum]
          if not bucket then
            bucket = { d }
            by_line[lnum] = bucket
            off_lines[#off_lines + 1] = lnum
          else
            bucket[#bucket + 1] = d
          end
        end
      end
      apply_chunk_handlers(namespace, resolved_bufnr, vis_chunk, active_builtin, opts_res)
      if #off_lines > 0 then
        local gen = (rust_handled and rust_handled.gen) or cancel_chunk_show(resolved_bufnr, namespace)
        local job = {
          gen = gen,
          tick = cur_tick,
          lines = off_lines,
          by_line = by_line,
          idx = 1,
          active_handlers = active_builtin,
          opts_res = opts_res,
        }
        local bp = pending_chunk_show[resolved_bufnr]
        if not bp then
          bp = {}
          pending_chunk_show[resolved_bufnr] = bp
        end
        bp[namespace] = job
        ensure_chunk_scroll_autocmd()
        schedule_chunk_slice(resolved_bufnr, namespace, job)
      end
    else
      apply_chunk_handlers(namespace, bufnr, diagnostics, active_builtin, opts_res)
    end
  end
end

--- Show diagnostics in a floating window.
---
---@param opts vim.diagnostic.Opts.Float?
---@return integer? float_bufnr
---@return integer? winid
function M.open_float(opts, ...)
  -- Support old (bufnr, opts) signature
  local bufnr --- @type integer?
  if opts == nil or type(opts) == 'number' then
    bufnr = opts
    opts = ... --- @type vim.diagnostic.Opts.Float
  else
    vim.validate('opts', opts, 'table', true)
  end

  opts = opts or {}
  bufnr = vim._resolve_bufnr(bufnr or opts.bufnr)

  do
    -- Resolve options with user settings from vim.diagnostic.config
    -- Unlike the other decoration functions (e.g. set_virtual_text, set_signs, etc.) `open_float`
    -- does not have a dedicated table for configuration options; instead, the options are mixed in
    -- with its `opts` table. We create a dedicated options table (`float_opts`) that inherits
    -- missing keys from the global configuration (`global_diagnostic_options.float`), which can
    -- be a table or a function.
    local o = global_diagnostic_options
    local t = type(o.float) == 'table' and o.float
      or (type(o.float) == 'function' and o.float(opts.namespace, bufnr) or {})
    local float_opts = vim.tbl_extend('keep', opts, t)
    opts = get_resolved_options({ float = float_opts }, nil, bufnr).float
  end

  local scope = ({ l = 'line', c = 'cursor', b = 'buffer' })[opts.scope] or opts.scope or 'line'
  local lnum, col --- @type integer, integer
  local opts_pos = opts.pos
  if scope == 'line' or scope == 'cursor' then
    if not opts_pos then
      local pos = api.nvim_win_get_cursor(0)
      lnum = pos[1] - 1
      col = pos[2]
    elseif type(opts_pos) == 'number' then
      lnum = opts_pos
    elseif type(opts_pos) == 'table' then
      lnum, col = opts_pos[1], opts_pos[2]
    else
      error("Invalid value for option 'pos'")
    end
  elseif scope ~= 'buffer' then
    error("Invalid value for option 'scope'")
  end

  local diagnostics = get_diagnostics(bufnr, opts --[[@as vim.diagnostic.GetOpts]], true)

  if scope == 'line' then
    --- @param d vim.Diagnostic
    diagnostics = vim.tbl_filter(function(d)
      local d_lnum, _, d_end_lnum, d_end_col = get_logical_pos(d)

      return lnum >= d_lnum
        and lnum <= d_end_lnum
        and (d_lnum == d_end_lnum or lnum ~= d_end_lnum or d_end_col ~= 0)
    end, diagnostics)
  elseif scope == 'cursor' then
    -- If `col` is past the end of the line, show if the cursor is on the last char in the line
    local line_length = #api.nvim_buf_get_lines(bufnr, lnum, lnum + 1, true)[1]
    --- @param d vim.Diagnostic
    diagnostics = vim.tbl_filter(function(d)
      local d_lnum, d_col, d_end_lnum, d_end_col = get_logical_pos(d)

      return lnum >= d_lnum
        and lnum <= d_end_lnum
        and (lnum ~= d_lnum or col >= math.min(d_col, line_length - 1))
        and ((d_lnum == d_end_lnum and d_col == d_end_col) or lnum ~= d_end_lnum or col < d_end_col)
    end, diagnostics)
  end

  if vim.tbl_isempty(diagnostics) then
    return
  end

  local severity_sort = if_nil(opts.severity_sort, global_diagnostic_options.severity_sort)
  if severity_sort then
    if type(severity_sort) == 'table' and severity_sort.reverse then
      table.sort(diagnostics, function(a, b)
        return diagnostic_cmp(a, b, 'severity', true)
      end)
    else
      table.sort(diagnostics, function(a, b)
        return diagnostic_cmp(a, b, 'severity', false)
      end)
    end
  end

  local lines = {} --- @type string[]
  local highlights = {} --- @type { hlname: string, prefix?: { length: integer, hlname: string? }, suffix?: { length: integer, hlname: string? } }[]
  local header = if_nil(opts.header, 'Diagnostics:')
  if header then
    vim.validate('header', header, { 'string', 'table' }, "'string' or 'table'")
    if type(header) == 'table' then
      -- Don't insert any lines for an empty string
      if #(header[1] or '') > 0 then
        lines[#lines + 1] = header[1]
        highlights[#highlights + 1] = { hlname = header[2] or 'Bold' }
      end
    elseif #header > 0 then
      lines[#lines + 1] = header
      highlights[#highlights + 1] = { hlname = 'Bold' }
    end
  end

  if opts.format then
    diagnostics = reformat_diagnostics(opts.format, diagnostics)
  end

  if opts.source and (opts.source ~= 'if_many' or count_sources(bufnr) > 1) then
    diagnostics = prefix_source(diagnostics)
  end

  local prefix_opt = opts.prefix
    or (scope == 'cursor' and #diagnostics <= 1) and ''
    or function(_, i)
      return string.format('%d. ', i)
    end

  local prefix, prefix_hl_group --- @type string?, string?
  if prefix_opt then
    vim.validate(
      'prefix',
      prefix_opt,
      { 'string', 'table', 'function' },
      "'string' or 'table' or 'function'"
    )
    if type(prefix_opt) == 'string' then
      prefix, prefix_hl_group = prefix_opt, 'NormalFloat'
    elseif type(prefix_opt) == 'table' then
      prefix, prefix_hl_group = prefix_opt[1] or '', prefix_opt[2] or 'NormalFloat'
    end
  end

  local suffix_opt = opts.suffix
    or function(diagnostic)
      return diagnostic.code and string.format(' [%s]', diagnostic.code) or ''
    end

  local suffix, suffix_hl_group --- @type string?, string?
  if suffix_opt then
    vim.validate(
      'suffix',
      suffix_opt,
      { 'string', 'table', 'function' },
      "'string' or 'table' or 'function'"
    )
    if type(suffix_opt) == 'string' then
      suffix, suffix_hl_group = suffix_opt, 'NormalFloat'
    elseif type(suffix_opt) == 'table' then
      suffix, suffix_hl_group = suffix_opt[1] or '', suffix_opt[2] or 'NormalFloat'
    end
  end

  ---@type table<integer, lsp.Location>
  local related_info_locations = {}
  for i, diagnostic in ipairs(diagnostics) do
    if type(prefix_opt) == 'function' then
      --- @cast prefix_opt fun(...): string?, string?
      local prefix0, prefix_hl_group0 = prefix_opt(diagnostic, i, #diagnostics)
      prefix, prefix_hl_group = prefix0 or '', prefix_hl_group0 or 'NormalFloat'
    end
    if type(suffix_opt) == 'function' then
      --- @cast suffix_opt fun(...): string?, string?
      local suffix0, suffix_hl_group0 = suffix_opt(diagnostic, i, #diagnostics)
      suffix, suffix_hl_group = suffix0 or '', suffix_hl_group0 or 'NormalFloat'
    end
    local hiname = floating_highlight_map[diagnostic.severity]
    local message_lines = vim.split(diagnostic.message, '\n')
    local default_pre = string.rep(' ', #prefix)
    for j = 1, #message_lines do
      local pre = j == 1 and prefix or default_pre
      local suf = j == #message_lines and suffix or ''
      lines[#lines + 1] = pre .. message_lines[j] .. suf
      highlights[#highlights + 1] = {
        hlname = hiname,
        prefix = {
          length = j == 1 and #prefix or 0,
          hlname = prefix_hl_group,
        },
        suffix = {
          length = #suf,
          hlname = suffix_hl_group,
        },
      }
    end

    ---@type lsp.DiagnosticRelatedInformation[]
    local related_info = vim.tbl_get(diagnostic, 'user_data', 'lsp', 'relatedInformation') or {}

    -- Below the diagnostic, show its LSP related information (if any) in the form of file name and
    -- range, plus description.
    for _, info in ipairs(related_info) do
      local location = info.location
      local file_name = vim.fs.basename(vim.uri_to_fname(location.uri))
      local info_suffix = ': ' .. info.message
      related_info_locations[#lines + 1] = location
      lines[#lines + 1] = string.format(
        '%s%s:%s:%s%s',
        default_pre,
        file_name,
        location.range.start.line + 1,
        location.range.start.character + 1,
        info_suffix
      )
      highlights[#highlights + 1] = {
        hlname = '@string.special.path',
        prefix = {
          length = #default_pre,
          hlname = prefix_hl_group,
        },
        suffix = {
          length = #info_suffix,
          hlname = 'NormalFloat',
        },
      }
    end
  end

  -- Used by open_floating_preview to allow the float to be focused
  if not opts.focus_id then
    opts.focus_id = scope
  end

  --- @diagnostic disable-next-line: param-type-mismatch
  local float_bufnr, winnr = vim.lsp.util.open_floating_preview(lines, 'plaintext', opts)
  vim.bo[float_bufnr].path = vim.bo[bufnr].path

  -- TODO: Handle this generally (like vim.ui.open()), rather than overriding gf.
  vim.keymap.set('n', 'gf', function()
    local cursor_row = api.nvim_win_get_cursor(0)[1]
    local location = related_info_locations[cursor_row]
    if location then
      -- Split the window before calling `show_document` so the window doesn't disappear.
      vim.cmd.split()
      vim.lsp.util.show_document(location, 'utf-16', { focus = true })
    else
      vim.cmd.normal({ 'gf', bang = true })
    end
  end, { buf = float_bufnr, remap = false })

  --- @diagnostic disable-next-line: deprecated
  local add_highlight = api.nvim_buf_add_highlight

  for i, hl in ipairs(highlights) do
    local line = lines[i]
    local prefix_len = hl.prefix and hl.prefix.length or 0
    local suffix_len = hl.suffix and hl.suffix.length or 0
    if prefix_len > 0 then
      add_highlight(float_bufnr, -1, hl.prefix.hlname, i - 1, 0, prefix_len)
    end
    add_highlight(float_bufnr, -1, hl.hlname, i - 1, prefix_len, #line - suffix_len)
    if suffix_len > 0 then
      add_highlight(float_bufnr, -1, hl.suffix.hlname, i - 1, #line - suffix_len, -1)
    end
  end

  return float_bufnr, winnr
end

--- Remove all diagnostics from the given namespace.
---
--- Unlike |vim.diagnostic.hide()|, this function removes all saved
--- diagnostics. They cannot be redisplayed using |vim.diagnostic.show()|. To
--- simply remove diagnostic decorations in a way that they can be
--- re-displayed, use |vim.diagnostic.hide()|.
---
---@param namespace integer? Diagnostic namespace. When omitted, remove
---                          diagnostics from all namespaces.
---@param bufnr integer? Remove diagnostics for the given buffer. When omitted,
---                     diagnostics are removed for all buffers.
function M.reset(namespace, bufnr)
  vim.validate('namespace', namespace, 'number', true)
  vim.validate('bufnr', bufnr, 'number', true)

  local buffers = bufnr and { vim._resolve_bufnr(bufnr) } or vim.tbl_keys(diag_ns_keys)
  for _, iter_bufnr in ipairs(buffers) do
    local namespaces = namespace and { namespace } or vim.tbl_keys(visit_buffer(iter_bufnr))
    for _, iter_namespace in ipairs(namespaces) do
      mark_diag_ns(iter_bufnr, iter_namespace, true)
      if rvim_diag and iter_bufnr % 1 == 0 and iter_namespace % 1 == 0 then
        rvim_diag.diag_clear(iter_bufnr, iter_namespace)
      end
      drop_lua_list(iter_bufnr, iter_namespace)
      M.hide(iter_namespace, iter_bufnr)
    end

    if api.nvim_buf_is_valid(iter_bufnr) then
      api.nvim_exec_autocmds('DiagnosticChanged', {
        modeline = false,
        buf = iter_bufnr,
        data = { diagnostics = {} },
      })
    else
      diag_templates[iter_bufnr] = nil
      diag_ns_keys[iter_bufnr] = nil
      if rvim_diag and iter_bufnr % 1 == 0 then
        rvim_diag.diag_clear(iter_bufnr, nil)
      end
      drop_lua_list(iter_bufnr, nil)
    end
  end
end

--- Configuration table with the following keys:
--- @class vim.diagnostic.setqflist.Opts
--- @inlinedoc
---
--- Only add diagnostics from the given namespace(s).
--- @field namespace? integer[]|integer
---
--- Open quickfix list after setting.
--- (default: `true`)
--- @field open? boolean
---
--- Title of quickfix list. Defaults to "Diagnostics". If there's already a quickfix list with this
--- title, it's updated. If not, a new quickfix list is created.
--- @field title? string
---
--- See |diagnostic-severity|.
--- @field severity? vim.diagnostic.SeverityFilter
---
--- A function that takes a diagnostic as input and returns a string or nil.
--- If the return value is nil, the diagnostic is not displayed in the quickfix list.
--- Else the output text is used to display the diagnostic.
--- @field format? fun(diagnostic:vim.Diagnostic): string?

--- Add all diagnostics to the quickfix list.
---
---@param opts? vim.diagnostic.setqflist.Opts
function M.setqflist(opts)
  set_list(false, opts)
end

---Configuration table with the following keys:
--- @class vim.diagnostic.setloclist.Opts
--- @inlinedoc
---
--- Only add diagnostics from the given namespace(s).
--- @field namespace? integer[]|integer
---
--- Window number to set location list for.
--- (default: `0`)
--- @field winnr? integer
---
--- Open the location list after setting.
--- (default: `true`)
--- @field open? boolean
---
--- Title of the location list. Defaults to "Diagnostics".
--- @field title? string
---
--- See |diagnostic-severity|.
--- @field severity? vim.diagnostic.SeverityFilter
---
--- A function that takes a diagnostic as input and returns a string or nil.
--- If the return value is nil, the diagnostic is not displayed in the location list.
--- Else the output text is used to display the diagnostic.
--- @field format? fun(diagnostic:vim.Diagnostic): string?

--- Add buffer diagnostics to the location list.
---
---@param opts? vim.diagnostic.setloclist.Opts
function M.setloclist(opts)
  set_list(true, opts)
end

--- Enables or disables diagnostics.
---
--- To "toggle", pass the inverse of `is_enabled()`:
---
--- ```lua
--- vim.diagnostic.enable(not vim.diagnostic.is_enabled())
--- ```
---
--- @param enable (boolean|nil) true/nil to enable, false to disable
--- @param filter vim.diagnostic.Filter?
function M.enable(enable, filter)
  filter = filter or {}
  vim.validate('enable', enable, 'boolean', true)
  vim.validate('filter', filter, 'table', true)

  enable = enable == nil and true or enable
  local bufnr = filter.bufnr
  local ns_id = filter.ns_id

  if not bufnr then
    if not ns_id then
      --- @type table<integer,true|table<integer,true>>
      diagnostic_disabled = (
        enable
          -- Enable everything by setting diagnostic_disabled to an empty table.
          and {}
        -- Disable everything (including as yet non-existing buffers and namespaces) by setting
        -- diagnostic_disabled to an empty table and set its metatable to always return true.
        or setmetatable({}, {
          __index = function()
            return true
          end,
        })
      )
    else
      local ns = M.get_namespace(ns_id)
      ns.disabled = not enable
    end
  else
    bufnr = vim._resolve_bufnr(bufnr)
    if not ns_id then
      diagnostic_disabled[bufnr] = (not enable) and true or nil
    else
      if type(diagnostic_disabled[bufnr]) ~= 'table' then
        if enable then
          return
        end
        diagnostic_disabled[bufnr] = {}
      end
      diagnostic_disabled[bufnr][ns_id] = (not enable) and true or nil
    end
  end

  if enable then
    M.show(ns_id, bufnr)
  else
    M.hide(ns_id, bufnr)
  end
end

--- Parse a diagnostic from a string.
---
--- For example, consider a line of output from a linter:
---
--- ```
--- WARNING filename:27:3: Variable 'foo' does not exist
--- ```
---
--- This can be parsed into |vim.Diagnostic| structure with:
---
--- ```lua
--- local s = "WARNING filename:27:3: Variable 'foo' does not exist"
--- local pattern = "^(%w+) %w+:(%d+):(%d+): (.+)$"
--- local groups = { "severity", "lnum", "col", "message" }
--- vim.diagnostic.match(s, pattern, groups, { WARNING = vim.diagnostic.WARN })
--- ```
---
---@param str string String to parse diagnostics from.
---@param pat string Lua pattern with capture groups.
---@param groups string[] List of fields in a |vim.Diagnostic| structure to
---                    associate with captures from {pat}.
---@param severity_map table A table mapping the severity field from {groups}
---                          with an item from |vim.diagnostic.severity|.
---@param defaults table? Table of default values for any fields not listed in {groups}.
---                       When omitted, numeric values default to 0 and "severity" defaults to
---                       ERROR.
---@return vim.Diagnostic?: |vim.Diagnostic| structure or `nil` if {pat} fails to match {str}.
function M.match(str, pat, groups, severity_map, defaults)
  vim.validate('str', str, 'string')
  vim.validate('pat', pat, 'string')
  vim.validate('groups', groups, 'table')
  vim.validate('severity_map', severity_map, 'table', true)
  vim.validate('defaults', defaults, 'table', true)

  --- @type table<string,vim.diagnostic.Severity>
  severity_map = severity_map or M.severity

  local matches = { str:match(pat) } --- @type any[]
  if vim.tbl_isempty(matches) then
    return
  end

  local diagnostic = {} --- @type table<string,any>

  for i, match in ipairs(matches) do
    local field = groups[i]
    if field == 'severity' then
      diagnostic[field] = severity_map[match]
    elseif field == 'lnum' or field == 'end_lnum' or field == 'col' or field == 'end_col' then
      diagnostic[field] = vim._assert_integer(match) - 1
    elseif field then
      diagnostic[field] = match
    end
  end

  diagnostic = vim.tbl_extend('keep', diagnostic, defaults or {}) --- @type vim.Diagnostic
  diagnostic.severity = diagnostic.severity or M.severity.ERROR
  diagnostic.col = diagnostic.col or 0
  diagnostic.end_lnum = diagnostic.end_lnum or diagnostic.lnum
  diagnostic.end_col = diagnostic.end_col or diagnostic.col
  return diagnostic
end

local errlist_type_map = {
  [M.severity.ERROR] = 'E',
  [M.severity.WARN] = 'W',
  [M.severity.INFO] = 'I',
  [M.severity.HINT] = 'N',
}

--- Convert a list of diagnostics to a list of quickfix items that can be
--- passed to |setqflist()| or |setloclist()|.
---
---@param diagnostics vim.Diagnostic[]
---@return table[] : Quickfix list items |setqflist-what|
function M.toqflist(diagnostics)
  vim.validate('diagnostics', diagnostics, vim.islist, 'a list of diagnostics')

  local list = {} --- @type table[]
  for _, v in ipairs(diagnostics) do
    local item = {
      bufnr = v.bufnr,
      lnum = v.lnum + 1,
      col = v.col and (v.col + 1) or nil,
      end_lnum = v.end_lnum and (v.end_lnum + 1) or nil,
      end_col = v.end_col and (v.end_col + 1) or nil,
      text = v.message,
      nr = tonumber(v.code),
      type = errlist_type_map[v.severity] or 'E',
      valid = 1,
    }
    table.insert(list, item)
  end
  table.sort(list, function(a, b)
    if a.bufnr == b.bufnr then
      if a.lnum == b.lnum then
        return a.col < b.col
      else
        return a.lnum < b.lnum
      end
    else
      return a.bufnr < b.bufnr
    end
  end)
  return list
end

--- Configuration table with the following keys:
--- @class vim.diagnostic.fromqflist.Opts
--- @inlinedoc
---
--- When true, items with valid=0 are appended to the previous valid item's
--- message with a newline. (default: false)
--- @field merge_lines? boolean

--- Convert a list of quickfix items to a list of diagnostics.
---
---@param list vim.quickfix.entry[] List of quickfix items from |getqflist()| or |getloclist()|.
---@param opts? vim.diagnostic.fromqflist.Opts
---@return vim.Diagnostic[]
function M.fromqflist(list, opts)
  vim.validate('list', list, 'table')

  opts = opts or {}
  local merge = opts.merge_lines

  local diagnostics = {} --- @type vim.Diagnostic[]
  local last_diag --- @type vim.Diagnostic?
  for _, item in ipairs(list) do
    if item.valid == 1 then
      local lnum = math.max(0, item.lnum - 1)
      local col = math.max(0, item.col - 1)
      local end_lnum = item.end_lnum > 0 and (item.end_lnum - 1) or lnum
      local end_col = item.end_col > 0 and (item.end_col - 1) or col
      local code = item.nr > 0 and item.nr or nil
      local severity = item.type ~= '' and M.severity[item.type:upper()] or M.severity.ERROR
      local diag = {
        bufnr = item.bufnr,
        lnum = lnum,
        col = col,
        end_lnum = end_lnum,
        end_col = end_col,
        severity = severity,
        message = item.text,
        code = code,
      }
      diagnostics[#diagnostics + 1] = diag
      last_diag = diag
    elseif merge and last_diag then
      last_diag.message = last_diag.message .. '\n' .. item.text
    end
  end
  return diagnostics
end

local hl_map = {
  [M.severity.ERROR] = 'DiagnosticSignError',
  [M.severity.WARN] = 'DiagnosticSignWarn',
  [M.severity.INFO] = 'DiagnosticSignInfo',
  [M.severity.HINT] = 'DiagnosticSignHint',
}
local default_status_signs = {
  [M.severity.ERROR] = 'E',
  [M.severity.WARN] = 'W',
  [M.severity.INFO] = 'I',
  [M.severity.HINT] = 'H',
}

--- Returns formatted string with diagnostics for the current buffer.
--- The severities with 0 diagnostics are left out.
--- Example `E:2 W:3 I:4 H:5`
---
--- To customise appearance, see |vim.diagnostic.Opts.Status|.
---
---@param bufnr? integer Buffer number to get diagnostics from.
---                      Defaults to 0 for the current buffer
---
---@return string
function M.status(bufnr)
  vim.validate('bufnr', bufnr, 'number', true)
  bufnr = bufnr or 0
  local config = assert(M.config()).status or {} --- @type vim.diagnostic.Opts.Status
  vim.validate('config.format', config.format, 'function', true)

  local counts = M.count(bufnr)
  local format = config.format
  local result_str --- @type string
  if type(format) == 'function' then
    result_str = format(counts)
  else
    local signs_config = assert(vim.diagnostic.config()).signs
    local signs = type(signs_config) == 'table' and signs_config.text or default_status_signs
    result_str = vim
      .iter(pairs(counts))
      :map(function(severity, count)
        return ('%%#%s#%s:%s'):format(hl_map[severity], signs[severity], count)
      end)
      :join(' ')
  end

  if result_str:len() > 0 then
    result_str = result_str .. '%##'
  end

  return result_str
end

status_autocmd_id = api.nvim_create_autocmd('DiagnosticChanged', {
  group = api.nvim_create_augroup('nvim.diagnostic.status', {}),
  callback = function(ev)
    if api.nvim_buf_is_loaded(ev.buf) then
      api.nvim__redraw({ buf = ev.buf, statusline = true })
    end
  end,
  desc = 'diagnostics component for the statusline',
})

return M
