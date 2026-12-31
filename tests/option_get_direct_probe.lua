-- Option reads for windows/buffers that are not current: values, errors and side effects.
-- Each record is "name<TAB>value"; the driver compares them with the C editor.
local out = {}
local function rec(name, value)
  out[#out + 1] = name .. '\t' .. vim.inspect(value):gsub('\n%s*', ' ')
end
local function get(name, opts)
  local ok, value = pcall(vim.api.nvim_get_option_value, name, opts)
  return ok and value or ('error: ' .. tostring(value))
end

-- Side-effect watchers: these events must not fire because of a read.
local events = {}
for _, event in ipairs({
  'BufEnter', 'BufLeave', 'BufWinEnter', 'BufWinLeave', 'WinEnter', 'WinLeave', 'WinNew',
  'WinClosed', 'TabEnter', 'TabLeave', 'BufNew', 'BufAdd', 'BufHidden', 'BufUnload',
  'OptionSet', 'DirChanged', 'CursorMoved', 'WinScrolled',
}) do
  vim.api.nvim_create_autocmd(event, {
    callback = function()
      if vim.g.t2_watch then
        events[#events + 1] = event
      end
    end,
  })
end

-- Window handles after the first option read of a hidden buffer, before anything else can create
-- the editor's autocmd window: the C editor enters the buffer through aucmd_prepbuf, which
-- allocates the autocmd window and so takes one window handle. rvi reads the buffer directly but
-- must reserve the same window so later handles stay the same.
do
  local hidden = vim.api.nvim_create_buf(true, false)
  local _ = { get('shiftwidth', { buf = hidden }), get('filetype', { buf = hidden }), vim.bo[hidden].tabstop }
  vim.cmd('split')
  rec('handles.after_option_get_new_window', vim.api.nvim_get_current_win())
  vim.cmd('close')
end

-- Fixture.
vim.o.shiftwidth = 3
vim.o.scrolloff = 2
local cur_win, cur_buf = vim.api.nvim_get_current_win(), vim.api.nvim_get_current_buf()
vim.api.nvim_buf_set_lines(cur_buf, 0, -1, false, { 'current' })

-- B: loaded, shown in a split, with buffer- and window-local values.
vim.cmd('new')
local win_b, buf_b = vim.api.nvim_get_current_win(), vim.api.nvim_get_current_buf()
vim.api.nvim_buf_set_lines(buf_b, 0, -1, false, { 'b1', 'b2', 'b3' })
vim.cmd('setlocal shiftwidth=7 expandtab filetype=lua tags=./b.tags undolevels=55 nomodified')
vim.cmd('setlocal number list scrolloff=4 statusline=B%f spell spelllang=de colorcolumn=+1')

-- C: hidden, modified.
vim.cmd('enew')
local buf_c = vim.api.nvim_get_current_buf()
vim.bo[buf_c].bufhidden = 'hide'
vim.api.nvim_buf_set_lines(buf_c, 0, -1, false, { 'c' })
vim.cmd('setlocal tabstop=5 textwidth=66')
vim.api.nvim_win_set_buf(win_b, buf_b)

-- D: listed but never loaded.
local buf_d = vim.fn.bufadd('t2-unloaded-buffer')
vim.bo[buf_d].buflisted = true

-- E: shown in another tab, in a window with its own syntax block (:ownsyntax).
vim.cmd('tabnew')
local win_e, buf_e = vim.api.nvim_get_current_win(), vim.api.nvim_get_current_buf()
vim.api.nvim_buf_set_lines(buf_e, 0, -1, false, { 'e' })
vim.cmd('setlocal softtabstop=9 fileformat=mac relativenumber wrap')
vim.cmd('ownsyntax')
vim.cmd('setlocal spelllang=fr spellcapcheck=X')
vim.cmd('tabprevious')
vim.api.nvim_set_current_win(cur_win)
assert(vim.api.nvim_get_current_buf() == cur_buf)

local info = vim.api.nvim_get_all_options_info()
local names = vim.tbl_keys(info)
table.sort(names)

local before = {
  win = vim.api.nvim_get_current_win(),
  buf = vim.api.nvim_get_current_buf(),
  tab = vim.api.nvim_get_current_tabpage(),
  wins = #vim.api.nvim_list_wins(),
  cursor = vim.api.nvim_win_get_cursor(0),
  ticks = {},
  cwd = vim.fn.getcwd(),
}
for _, b in ipairs({ buf_b, buf_c, buf_d, buf_e }) do
  before.ticks[#before.ticks + 1] = vim.api.nvim_buf_get_var(b, 'changedtick')
end

vim.g.t2_watch = true
local buffers = { B = buf_b, C = buf_c, D = buf_d, E = buf_e }
local windows = { B = win_b, E = win_e }
local function sorted_pairs(t)
  local keys = vim.tbl_keys(t)
  table.sort(keys)
  local i = 0
  return function()
    i = i + 1
    return keys[i], t[keys[i]]
  end
end
for _, name in ipairs(names) do
  local scope = info[name].scope
  if scope == 'buf' or info[name].global_local then
    for label, b in sorted_pairs(buffers) do
      rec(('buf.%s.%s'):format(label, name), get(name, { buf = b }))
      rec(('bo.%s.%s'):format(label, name), select(2, pcall(function()
        return vim.bo[b][name]
      end)))
      -- The deprecated getter reads the buffer-local slot (OPT_LOCAL).
      rec(('buf.deprecated.%s.%s'):format(label, name), select(2, pcall(vim.api.nvim_buf_get_option, b, name)))
    end
  end
  if scope == 'win' then
    for label, w in sorted_pairs(windows) do
      rec(('win.%s.%s'):format(label, name), get(name, { win = w }))
      rec(('win.local.%s.%s'):format(label, name), get(name, { win = w, scope = 'local' }))
      rec(('win.global.%s.%s'):format(label, name), get(name, { win = w, scope = 'global' }))
      rec(('win.deprecated.%s.%s'):format(label, name), select(2, pcall(vim.api.nvim_win_get_option, w, name)))
    end
    -- Window option asked through a buffer: the editor chooses the window.
    rec(('buf.winopt.B.%s'):format(name), get(name, { buf = buf_b }))
    rec(('buf.winopt.D.%s'):format(name), get(name, { buf = buf_d }))
  end
  if scope == 'buf' then
    for label, w in sorted_pairs(windows) do
      rec(('win.bufopt.%s.%s'):format(label, name), get(name, { win = w }))
    end
  end
end
-- Deprecated per-object getters use the same path.
rec('deprecated.buf_get_option', vim.api.nvim_buf_get_option(buf_b, 'shiftwidth'))
rec('deprecated.win_get_option', vim.api.nvim_win_get_option(win_e, 'relativenumber'))
vim.g.t2_watch = false

local after = {
  win = vim.api.nvim_get_current_win(),
  buf = vim.api.nvim_get_current_buf(),
  tab = vim.api.nvim_get_current_tabpage(),
  wins = #vim.api.nvim_list_wins(),
  cursor = vim.api.nvim_win_get_cursor(0),
  ticks = {},
  cwd = vim.fn.getcwd(),
}
for _, b in ipairs({ buf_b, buf_c, buf_d, buf_e }) do
  after.ticks[#after.ticks + 1] = vim.api.nvim_buf_get_var(b, 'changedtick')
end
rec('state.unchanged', vim.deep_equal(before, after))
rec('state.events', events)
rec('state.loaded_D', vim.api.nvim_buf_is_loaded(buf_d))
rec('state.modified_C', vim.bo[buf_c].modified)
-- Window handles allocated after the reads (the C editor's autocmd window takes one).
vim.cmd('split')
rec('handles.next_window_id', vim.api.nvim_get_current_win())

vim.fn.writefile(out, vim.env.T2_REPORT)
