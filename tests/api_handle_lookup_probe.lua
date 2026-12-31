-- API buffer/window/tabpage handles are resolved in Rust straight from the handle maps (perf round 10).
-- Compare results and error messages for current (0), valid, wiped, closed, negative, huge and
-- never-used handles, after many buffers/windows/tabs were created and removed (map growth,
-- deletions and reuse), from Lua and from Vimscript.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local a = vim.api
local function try(f, ...)
  local ok, v = pcall(f, ...)
  return {ok, v}
end
local function probe_buffers(label, ids)
  record(label .. ' buffers', function()
    local out = {}
    for _, id in ipairs(ids) do
      out[#out + 1] = {id, try(a.nvim_buf_line_count, id), try(a.nvim_buf_is_valid, id), try(a.nvim_buf_get_name, id),
        try(a.nvim_buf_get_lines, id, 0, 1, false), try(a.nvim_buf_is_loaded, id), try(a.nvim_buf_get_var, id, 'tag')}
    end
    return out
  end)
end
local function probe_windows(label, ids)
  record(label .. ' windows', function()
    local out = {}
    for _, id in ipairs(ids) do
      out[#out + 1] = {id, try(a.nvim_win_get_buf, id), try(a.nvim_win_is_valid, id), try(a.nvim_win_get_cursor, id),
        try(a.nvim_win_get_number, id), try(a.nvim_win_get_tabpage, id)}
    end
    return out
  end)
end
local function probe_tabs(label, ids)
  record(label .. ' tabpages', function()
    local out = {}
    for _, id in ipairs(ids) do
      out[#out + 1] = {id, try(a.nvim_tabpage_is_valid, id), try(a.nvim_tabpage_get_number, id), try(a.nvim_tabpage_get_win, id),
        try(a.nvim_tabpage_list_wins, id)}
    end
    return out
  end)
end
local odd = {0, -1, -2147483648, 2147483647, 999999, 1.5, 3.99}

a.nvim_buf_set_lines(0, 0, -1, false, {'first', 'line two'})
probe_buffers('initial', vim.list_extend({1, 2}, odd))
probe_windows('initial', vim.list_extend({1000, 1001}, odd))
probe_tabs('initial', vim.list_extend({1, 2}, odd))

-- Grow the buffer map past several rehashes, delete every third buffer, keep tags to tell them apart.
local bufs = {}
for i = 1, 300 do
  local b = a.nvim_create_buf(i % 2 == 0, true)
  a.nvim_buf_set_lines(b, 0, -1, false, {'buf ' .. i, ('x'):rep(i % 7)})
  a.nvim_buf_set_var(b, 'tag', i)
  bufs[#bufs + 1] = b
end
for i = 3, #bufs, 3 do a.nvim_buf_delete(bufs[i], {force = true}) end
local sample = {}
for i = 1, #bufs, 7 do sample[#sample + 1] = bufs[i] end
for i = 3, #bufs, 21 do sample[#sample + 1] = bufs[i] end
sample[#sample + 1] = bufs[#bufs] + 1
probe_buffers('grown', vim.list_extend(sample, odd))

-- Windows and tab pages created and closed in several tabs.
local wins, tabs = {}, {a.nvim_get_current_tabpage()}
for t = 1, 6 do
  vim.cmd('tabnew')
  tabs[#tabs + 1] = a.nvim_get_current_tabpage()
  for _ = 1, 4 do vim.cmd('split') wins[#wins + 1] = a.nvim_get_current_win() end
  a.nvim_win_set_buf(0, bufs[t * 9 + 1])
end
for i = 2, #wins, 3 do a.nvim_win_close(wins[i], true) end
vim.cmd('tabclose ' .. a.nvim_tabpage_get_number(tabs[3]))
vim.cmd('tabnext 2')
probe_windows('grown', vim.list_extend(vim.list_slice(wins, 1, #wins), odd))
probe_tabs('grown', vim.list_extend(vim.list_slice(tabs, 1, #tabs), {tabs[#tabs] + 1, 0, -1}))

-- Wiped buffers and reused numbers.
for i = 1, 30 do vim.cmd('silent! bwipeout! ' .. bufs[i]) end
for _ = 1, 5 do bufs[#bufs + 1] = a.nvim_create_buf(true, false) end
probe_buffers('wiped', {bufs[1], bufs[2], bufs[31], bufs[#bufs], bufs[#bufs - 4], 0})

-- The same lookups through Vimscript calls of API functions.
record('vimscript', function()
  return vim.fn.execute({
    'for id in [0, 1, ' .. bufs[40] .. ', ' .. bufs[1] .. ', 999999, -5]',
    '  try | echo id nvim_buf_line_count(id) nvim_buf_is_valid(id) | catch | echo id v:exception | endtry',
    'endfor',
    'for id in [0, ' .. wins[1] .. ', ' .. wins[2] .. ', 1, 999999]',
    '  try | echo id nvim_win_get_buf(id) nvim_win_is_valid(id) | catch | echo id v:exception | endtry',
    'endfor',
    'for id in [0, ' .. tabs[1] .. ', ' .. tabs[3] .. ', 999999]',
    '  try | echo id nvim_tabpage_get_number(id) | catch | echo id v:exception | endtry',
    'endfor',
  })
end)

vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
