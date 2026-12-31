-- has() for a feature answered by a provider must keep v:shell_error and must
-- not touch v:val while map() or filter() is running; both must match the C editor.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
for _, feature in ipairs({'python3', 'ruby', 'perl', 'node', 'clipboard', 'pythonx', 'clipboard_working', 'reovim_no_such_feature', 'nvim', 'unix'}) do
  record('v:shell_error after has(' .. feature .. ')', function()
    vim.fn.system('exit 3')
    local before = vim.v.shell_error
    local result = vim.fn.has(feature)
    return {before, result, vim.v.shell_error}
  end)
end
local expressions = {
  [[map(['abc', 'def'], 'has("reovim_no_such_feature") . v:val')]],
  [[map(['abc', 'def'], 'has("node") . v:val . v:shell_error')]],
  [[map([10, 20], 'has("perl") + v:val')]],
  [[map([1.5, 2.5], 'has("ruby") + v:val')]],
  [=[map([[1], [2]], 'has("python3") + len(v:val)')]=],
  [[map({'k': 'value'}, 'has("reovim_no_such_feature") . v:key . v:val')]],
  [[filter(['abc', 'def'], 'has("reovim_no_such_feature") == 0 && v:val ==# "abc"')]],
  [[map(['abc'], 'has("nvim") . v:val')]],
}
for _, expression in ipairs(expressions) do
  record(expression, function()
    vim.fn.system('exit 3')
    return {vim.api.nvim_eval(expression), vim.v.shell_error}
  end)
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
