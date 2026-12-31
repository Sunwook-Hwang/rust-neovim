-- :substitute {delimiter}: a byte above 0x7f is not a letter for the C editor's
-- delimiter check, so it is accepted as the pattern delimiter and not rejected
-- with E146. ASCII letters stay rejected. The cases have no closing delimiter,
-- so they do not depend on how the closing delimiter is searched for.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local commands = {
  'substitute é', 's é', 's éone', 's ÿone', 's ❤one', '2smagic éthree', '3snomagic éfour', '%s étwo',
  's \233one', 's \255one', 's \195one', 's \170one', 's \181one', 's \128one', 's \215one',
  's éone | let g:probe_tail = 1', '&&é',
  's aoneaXa', 's ZoneZXZ', 's #one#X#', 's 1', 's', 's\\é',
}
for _, command in ipairs(commands) do
  local label = command:gsub('[\128-\255]', function(c) return ('\\x%02x'):format(c:byte()) end)
  record(label, function()
    vim.api.nvim_buf_set_lines(0, 0, -1, false, {'one two', 'three', 'four five six'})
    vim.fn.setreg('/', 'two')
    vim.g.probe_tail = 0
    vim.v.errmsg = ''
    local result = {pcall(vim.api.nvim_exec2, command, {output = true})}
    return {result, vim.v.errmsg, vim.fn.getreg('/'), vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.g.probe_tail}
  end)
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
