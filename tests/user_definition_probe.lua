local rows = {}
local function serializable(value)
  if type(value) == "function" then return "function-present" end
  if type(value) == "table" then
    for key, item in pairs(value) do value[key] = serializable(item) end
  end
  return value
end
local inputs = {
  'command', 'command RustDef', 'command lower echo hi', 'command 123 echo hi',
  'command Next echo hi', 'command N echo hi', 'command Ne echo hi',
  'command -bogus RustDef echo hi', 'command -complete=buffer RustDef echo hi',
  'command -complete=custom RustDef echo hi', 'command -nargs=7 RustDef echo hi',
  'command -nargs=* -complete=buffer RustDefAlpha echo hi',
  'command RustDefAlpha echo replacement', 'command! RustDefAlpha echo replacement',
  'command -buffer -nargs=? RustDefLocal echo hi', 'command -count=3 RustDefCount echo hi',
  'command -addr=lines -range=% RustDefRange echo hi',
  'command -nargs=* -complete=customlist,RustDefComplete -unknown RustDefFail echo hi',
  'command -nargs=* -complete=customlist,RustDefComplete lower echo hi',
  'command -nargs=* -complete=customlist,RustDefComplete Next echo hi',
  'command -nargs=* -complete=customlist,RustDefComplete RustDefBad-name echo hi',
  'command -nargs=* -complete=customlist,RustDefComplete RustDefCustom echo hi',
  'command -nargs=* -complete=customlist,RustDefComplete RustDefCustom echo hi',
  'command! -nargs=* -complete=customlist,RustDefComplete RustDefCustom echo replacement',
}
vim.cmd('function! RustDefComplete(A,L,P)\nreturn ["one", "two"]\nendfunction')
for _, input in ipairs(inputs) do
  local ok, result = pcall(vim.api.nvim_exec2, input, { output = true })
  rows[#rows + 1] = { input = input, ok = ok, result = result,
    global = vim.api.nvim_get_commands({}), local_commands = vim.api.nvim_buf_get_commands(0, {}) }
end
vim.cmd('comclear')
rows[#rows + 1] = { global = vim.api.nvim_get_commands({}), local_commands = vim.api.nvim_buf_get_commands(0, {}) }
local file = assert(io.open(os.getenv('REOVIM_REPORT'), 'w'))
file:write(vim.json.encode(serializable(rows))); file:close()
vim.cmd('qa!')
