-- :redir => {var}: the error for a missing or malformed variable name and the
-- captured text must match the C editor.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local commands = {
  'redir =>', 'redir => ', 'redir =>>', 'redir => 1x', 'redir => -', 'redir => #x', 'redir => [x]',
  'redir => x y', 'redir => x.', 'redir => g:probe_dict.missing.key', 'redir => v:count',
  'redir => g:probe_text', 'redir =>> g:probe_text', 'redir => g:probe_dict.text',
}
for _, command in ipairs(commands) do
  record(command, function()
    vim.cmd('silent! redir END')
    vim.g.probe_text = 'old'
    vim.g.probe_dict = {}
    vim.v.errmsg = ''
    local started = {pcall(vim.api.nvim_exec2, command, {output = true})}
    local captured = {pcall(vim.api.nvim_exec2, 'echo "captured"', {output = true})}
    local stopped = {pcall(vim.api.nvim_exec2, 'redir END', {output = true})}
    return {started, captured, stopped, vim.v.errmsg, vim.g.probe_text, vim.g.probe_dict}
  end)
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
