local rows = {}
local function run(command)
  local ok, result = pcall(vim.api.nvim_exec2, command, { output = true })
  assert(ok, command .. ': ' .. tostring(result))
  rows[#rows + 1] = { command = command, output = result.output }
end
run('aunmenu *')
local modes = { 'n', 'v', 'x', 's', 'o', 'i', 'c', 'tl', 't', 'a', '' }
for index, mode in ipairs(modes) do
  local name = 'RustMenus.Item' .. index
  run(mode .. 'menu ' .. name .. ' echo ' .. index)
  rows[#rows + 1] = { name = name, info = vim.fn.menu_info(name, mode == 't' and 'n' or mode) }
end
run('nnoremenu RustMenus.Escaped\\.Name<TAB>Ctrl-X echo 100')
run('nmenu RustMenus.&Mnemonic echo 101')
run('nmenu RustMenus.&&Ampersand echo 102')
run('nmenu RustMenus.-separator- <Nop>')
run('nmenu PopUp.Hidden echo 103')
run('nmenu ToolBar.Tool echo 104')
run('nmenu ]Hidden.Item echo 105')
run('nmenu RustMenus')
run('menu RustMenus')
for _, name in ipairs({ 'RustMenus.Escaped\\.Name', 'RustMenus.Mnemonic', 'RustMenus.&Mnemonic', 'RustMenus.-separator-' }) do
  rows[#rows + 1] = { name = name, info = vim.fn.menu_info(name, 'n') }
end
run('nunmenu RustMenus.Escaped\\.Name')
run('aunmenu *')
vim.fn.writefile({ vim.json.encode(rows) }, assert(os.getenv('REOVIM_REPORT')))
vim.cmd('qa!')
