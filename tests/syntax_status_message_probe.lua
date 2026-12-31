-- ":syntax conceal", ":syntax case", ":syntax foldlevel" and ":syntax spell"
-- without an argument report the current setting with msg(), which starts a
-- new message line and keeps the message on the screen after a redraw. The
-- line break shows in captured output when messages scroll (in a function or
-- under :global).
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local function capture(script)
  vim.v.errmsg = ''
  return {pcall(vim.api.nvim_exec2, script, {output = true})}, vim.v.errmsg
end
local settings = {
  '', 'syn conceal on', 'syn conceal off', 'syn case ignore', 'syn case match',
  'syn foldlevel minimum', 'syn foldlevel start', 'syn spell toplevel', 'syn spell notoplevel', 'syn spell default',
  'syn iskeyword @,48-57', 'syn iskeyword clear',
}
local queries = {
  'syn conceal', 'syn case', 'syn foldlevel', 'syn spell', 'syn iskeyword', 'syntax conceal', 'syn conceal ', 'sy case',
  'syn conceal\nsyn case', 'syn spell\nsyn foldlevel\nsyn iskeyword', 'echo "one"\nsyn spell', 'syn case\necho "two"',
  'echon "one"\nsyn conceal', 'syn iskeyword\nsyn case', 'silent syn case', 'if 0\nsyn case\nendif', 'syn spell | echo "bar"',
}
for _, setting in ipairs(settings) do
  for _, query in ipairs(queries) do
    record(setting .. ' / ' .. query, function()
      vim.api.nvim_exec2('syntax clear\nsyn conceal off\nsyn case match\nsyn foldlevel start\nsyn spell default\nsyn iskeyword clear', {})
      vim.api.nvim_exec2(setting, {})
      local result = {}
      result.direct = {capture(query)}
      result.redirected = {capture('redir => g:probe_redir\n' .. query .. '\nredir END'), vim.g.probe_redir}
      result.in_function = {capture('function! ProbeStatus()\necho "start"\n' .. query .. '\nendfunction\ncall ProbeStatus()')}
      if not query:find('\n') then
        result.executed = {pcall(vim.fn.execute, query)}
        result.in_global = {pcall(vim.fn.execute, 'global/^/' .. query)}
      end
      vim.cmd('redraw!')
      pcall(vim.api.nvim_exec2, query, {})
      vim.cmd('redraw')
      result.last_row = ''
      for column = 1, 50 do
        result.last_row = result.last_row .. vim.fn.screenstring(vim.o.lines, column)
      end
      return result
    end)
  end
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
