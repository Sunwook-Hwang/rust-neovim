local report = {
  startup_error = vim.v.errmsg,
  api_version = vim.fn.api_info().version,
  options = {},
  mappings = {},
  commands = {},
  modules = {},
}
-- Local source changes affect the build label, not the API compatibility level.
report.api_version.build = nil
for _, name in ipairs({
  'number', 'relativenumber', 'tabstop', 'shiftwidth', 'expandtab',
  'ignorecase', 'smartcase', 'termguicolors', 'updatetime', 'timeoutlen',
  'signcolumn', 'statusline', 'winbar', 'completeopt', 'clipboard',
}) do
  report.options[name] = vim.api.nvim_get_option_value(name, {})
end
for _, mode in ipairs({ 'n', 'i', 'v', 'x', 's', 'o', 'c', 't' }) do
  local maps = {}
  for _, map in ipairs(vim.api.nvim_get_keymap(mode)) do
    maps[#maps + 1] = {
      lhs = map.lhs, rhs = map.rhs or '', desc = map.desc or '',
      callback = map.callback ~= nil, expr = map.expr, noremap = map.noremap,
      silent = map.silent, nowait = map.nowait,
    }
  end
  table.sort(maps, function(a, b) return a.lhs < b.lhs end)
  report.mappings[mode] = maps
end
for name, command in pairs(vim.api.nvim_get_commands({ builtin = false })) do
  report.commands[name] = {
    nargs = command.nargs, bang = command.bang, bar = command.bar,
    register = command.register,
    complete = type(command.complete) == 'function' and '<Lua callback>' or (command.complete or ''),
  }
end
for name in pairs(package.loaded) do
  report.modules[#report.modules + 1] = name
end
table.sort(report.modules)

-- Exercise config callbacks as well as buffer editing, undo, search and windows.
local buf = vim.api.nvim_create_buf(true, false)
vim.api.nvim_set_current_buf(buf)
vim.api.nvim_buf_set_lines(buf, 0, -1, false, { 'alpha', '한글🙂', 'omega' })
vim.cmd('let &ul = &ul') -- separate the following edit into its own undo block
vim.api.nvim_buf_set_lines(buf, 1, 2, false, { '수정🙂' })
vim.cmd('undo')
assert(vim.api.nvim_buf_get_lines(buf, 1, 2, false)[1] == '한글🙂')
vim.cmd('redo')
assert(vim.api.nvim_buf_get_lines(buf, 1, 2, false)[1] == '수정🙂')
vim.api.nvim_win_set_cursor(0, { 1, 0 })
assert(vim.fn.search('omega', 'W') == 3)
vim.cmd('vsplit')
assert(#vim.api.nvim_list_wins() >= 2)
vim.cmd('close')
report.edited_lines = vim.api.nvim_buf_get_lines(buf, 0, -1, false)
assert(vim.v.errmsg == '', vim.v.errmsg)
vim.fn.writefile({ vim.json.encode(report) }, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
