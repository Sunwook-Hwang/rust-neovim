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
run('menutranslate clear')
run('menutranslate &File &Fichier')
run('menutranslate A&&B Ampersand')
run('nmenu &File.&Open<TAB>Ctrl-O echo 200')
run('amenu A&&B.Shared echo 201')
run('nmenu &File.Combining\204\129 echo 202')
run('nmenu File')
run('nmenu A&&B')
rows[#rows + 1] = { translated = vim.fn.menu_info('File.Open', 'n') }
run('vunmenu A&&B.Shared')
run('iunmenu A&&B.Shared')
run('aunmenu *')
run('menutranslate clear')
run('nmenu TreeRoot.Branch.Leaf :let g:tree_menu_called = 17<CR>')
run('vmenu TreeRoot.Branch.Visual echo visual')
run('nmenu TreeRoot.Other echo other')
run('nmenu disable TreeRoot.Branch')
run('nmenu TreeRoot')
run('nmenu enable TreeRoot.*')
run('nmenu TreeRoot')
run('emenu n TreeRoot.Branch.Leaf')
rows[#rows + 1] = { called = vim.g.tree_menu_called }
for _, command in ipairs({ 'nmenu Missing', 'nmenu TreeRoot.Branch.Leaf.More', 'imenu TreeRoot.Branch.Visual', 'emenu TreeRoot.Branch', 'emenu TreeRoot.Other.More', 'nunmenu Missing', 'nunmenu TreeRoot.Other.More', 'nunmenu TreeRoot.Branch.Visual' }) do
  local ok, err = pcall(vim.cmd, command)
  assert(not ok, command .. ': expected menu error')
  rows[#rows + 1] = { command = command, error = tostring(err) }
end
run('nunmenu TreeRoot.Branch.Leaf')
run('menu TreeRoot')
run('vunmenu TreeRoot.Branch.Visual')
run('menu TreeRoot')
run('aunmenu *')
vim.g.menutrans_test = 'delete me'
vim.g.unrelated_translation_test = 'keep me'
run('menutranslate &Tools &Outils')
run('nmenu &Tools.&Item<TAB>Ctrl-I echo tools')
rows[#rows + 1] = { info = vim.fn.menu_info('Tools.Item', 'n') }
run('menutranslate clear')
assert(vim.g.menutrans_test == nil and vim.g.unrelated_translation_test == 'keep me')
rows[#rows + 1] = { deleted = vim.g.menutrans_test == nil, unrelated = vim.g.unrelated_translation_test }
for _, command in ipairs({ 'menutranslate', 'menutranslate Single', 'menutranslate Single ', 'menutranslate A.B C.D' }) do
  local ok, err = pcall(vim.cmd, command)
  rows[#rows + 1] = { command = command, ok = ok, error = not ok and tostring(err) or nil }
end
run('menutranslate clear')
run('aunmenu *')
vim.fn.writefile({ vim.json.encode(rows) }, assert(os.getenv('REOVIM_REPORT')))
vim.cmd('qa!')
