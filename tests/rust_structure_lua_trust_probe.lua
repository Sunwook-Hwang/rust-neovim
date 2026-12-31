-- Protected command-parent comparison; trust DB access is replaced by a recorder.
local rows, calls = {}, {}
vim.secure.trust = function(options)
  calls[#calls + 1] = {options.action, options.path or false, options.bufnr or false}
  return true, "recorded path"
end
for _,action in ipairs({"", "++deny", "++remove", "++bad", "++den", "++denyX", "++allow", "file", "한글", string.rep("x", 1024)}) do
  for _,suffix in ipairs({"", " path", "\tpath", "   한글/path", " path with spaces"}) do
    local command = "trust " .. action .. suffix
    local before = #calls
    local ok, err = pcall(vim.cmd, command)
    rows[#rows + 1] = {command, ok, ok and "" or tostring(err), #calls - before, calls[#calls] or false}
  end
end
vim.secure.trust = function() error("controlled trust callback failure") end
for _,command in ipairs({"trust", "trust ++deny path", "trust ++remove path"}) do
  local ok, err = pcall(vim.cmd, command)
  rows[#rows + 1] = {command, ok, ok and "" or tostring(err)}
end
vim.fn.writefile({vim.json.encode(rows)}, vim.env.REOVIM_REPORT)
vim.cmd("qa!")
