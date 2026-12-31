-- Native maps copy integer and pointer key/value slots inline (perf round 1).
-- Exercise the map users whose slots are 4, 8 and 16 bytes: memfile blocks
-- (int64 -> pointer) through :sort and line edits, buffer and window handles,
-- namespaces and highlight names (string keys), extmark ids, autocmd groups and
-- user commands, including deletions that move the last slot into a hole.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local function digest() return vim.fn.sha256(table.concat(vim.api.nvim_buf_get_lines(0, 0, -1, false), '\n')) end

local words = {'alpha', 'Beta', 'gamma 12', '', '  -7 delta', 'função', '日本語 3', 'naïve', 'x0x1f', '0b101', '1.5e3', 'zeta'}
local lines = {}
for i = 1, 6000 do
  local w = words[i * 7 % #words + 1]
  local line = w .. ' ' .. (i * 7919 % 1000)
  if i % 97 == 0 then line = string.rep('long', 600) .. i end
  if i % 211 == 0 then line = '\255\254 invalid ' .. i end
  if i % 13 == 0 then line = '' end
  lines[i] = line
end
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
for _, cmd in ipairs({'sort', 'sort!', 'sort i', 'sort u', 'sort n', 'sort! n', 'sort x', 'sort b', 'sort o', 'sort f',
                      [[sort /\a\+ /]], [[sort /\d\+/ r]], 'sort l', '100,2000sort', '5,5sort', 'sort u i'}) do
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  record(cmd, function() vim.cmd(cmd) return {digest(), vim.fn.line('$'), vim.fn.line('.')} end)
end
record('undo-redo', function()
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.cmd('sort') local a = digest() vim.cmd('silent undo') local b = digest() vim.cmd('silent redo')
  return {a, b, digest()}
end)
record('edits', function()
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  for i = 1, 3000 do
    local n = vim.api.nvim_buf_line_count(0)
    local at = i * 7919 % n
    if i % 3 == 0 then vim.api.nvim_buf_set_lines(0, at, at + 1, false, {})
    else vim.api.nvim_buf_set_lines(0, at, at, false, {'new ' .. i, 'и ' .. i}) end
  end
  return {digest(), vim.api.nvim_buf_line_count(0)}
end)
record('extmarks', function()
  local out = {}
  local ids = {}
  for i = 1, 400 do ids[i] = vim.api.nvim_create_namespace('probe-ns-' .. i) end
  for i = 1, 2000 do vim.api.nvim_buf_set_extmark(0, ids[i % 400 + 1], i % 50, 0, {id = i}) end
  for i = 1, 2000, 3 do vim.api.nvim_buf_del_extmark(0, ids[i % 400 + 1], i) end
  for i = 1, 400, 37 do out[#out + 1] = #vim.api.nvim_buf_get_extmarks(0, ids[i], 0, -1, {}) end
  out[#out + 1] = ids[1] == vim.api.nvim_get_namespaces()['probe-ns-1']
  vim.api.nvim_buf_clear_namespace(0, -1, 0, -1)
  out[#out + 1] = #vim.api.nvim_buf_get_extmarks(0, -1, 0, -1, {})
  return out
end)
record('highlights', function()
  for i = 1, 500 do vim.api.nvim_set_hl(0, 'ProbeGroup' .. i, {fg = i, bold = i % 2 == 0}) end
  local out = {}
  for i = 1, 500, 41 do out[#out + 1] = vim.api.nvim_get_hl(0, {name = 'ProbeGroup' .. i}) end
  out[#out + 1] = vim.fn.hlexists('ProbeGroup500')
  return out
end)
record('buffers', function()
  local made = {}
  for i = 1, 200 do made[i] = vim.api.nvim_create_buf(false, true) end
  for i = 1, 200, 2 do vim.api.nvim_buf_delete(made[i], {force = true}) end
  local out = {}
  for i = 1, 200, 9 do out[#out + 1] = vim.api.nvim_buf_is_valid(made[i]) end
  for i = 2, 200, 2 do vim.api.nvim_buf_delete(made[i], {force = true}) end
  out[#out + 1] = #vim.api.nvim_list_bufs()
  return out
end)
record('windows', function()
  local out = {}
  for _ = 1, 8 do vim.cmd('split') end
  out[#out + 1] = #vim.api.nvim_list_wins()
  vim.cmd('only')
  out[#out + 1] = #vim.api.nvim_list_wins()
  return out
end)
record('autocmd-groups', function()
  local out = {}
  for i = 1, 300 do vim.api.nvim_create_augroup('ProbeGroup' .. i, {}) end
  for i = 1, 300, 2 do vim.api.nvim_del_augroup_by_name('ProbeGroup' .. i) end
  out[#out + 1] = vim.fn.exists('#ProbeGroup2')
  out[#out + 1] = vim.fn.exists('#ProbeGroup3')
  for i = 1, 300 do vim.api.nvim_create_autocmd('User', {group = 'ProbeGroup' .. (i % 150 * 2 + 2), pattern = 'P' .. i, command = 'let g:hit = ' .. i}) end
  vim.api.nvim_exec_autocmds('User', {pattern = 'P77'})
  out[#out + 1] = vim.g.hit
  return out
end)
record('user-commands', function()
  for i = 1, 300 do vim.api.nvim_create_user_command('ProbeCmd' .. i, 'let g:cmd = ' .. i, {}) end
  for i = 1, 300, 3 do vim.api.nvim_del_user_command('ProbeCmd' .. i) end
  vim.cmd('ProbeCmd2')
  local out = {vim.g.cmd, vim.fn.exists(':ProbeCmd1'), vim.fn.exists(':ProbeCmd299')}
  out[#out + 1] = #vim.fn.getcompletion('ProbeCmd', 'command')
  return out
end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
