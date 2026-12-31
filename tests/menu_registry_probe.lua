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
run('amenu ExportRoot.&Alpha<TAB>Ctrl-A echo alpha')
run('nnoremenu <silent> ExportRoot.Empty <Nop>')
run('vmenu ExportRoot.Branch.Visual echo visual')
run('tlmenu ExportRoot.Terminal echo terminal')
run('tmenu ExportRoot.Tip tooltip text')
run('nmenu PopUp.Hidden echo hidden')
run('nmenu ]Hidden.Item echo hidden')
run('nmenu 1.Item echo numeric-one')
run('nmenu 2.Item echo numeric-two')
for _, mode in ipairs({ '', 'n', 'v', 'i', 'a', 'tl', 't', '!' }) do
  rows[#rows + 1] = { mode = mode, all = vim.fn.menu_get('', mode), root = vim.fn.menu_get('ExportRoot', mode), info = vim.fn.menu_info('ExportRoot', mode) }
end
for _, name in ipairs({ '', 'ExportRoot.Alpha', 'ExportRoot.&Alpha', 'ExportRoot.Empty', 'ExportRoot.Branch', 'ExportRoot.Terminal', 'ExportRoot.Tip', 'Missing' }) do
  rows[#rows + 1] = { name = name, info = vim.fn.menu_info(name, 'n') }
end
local arguments = { { 1, 2 }, { {}, 'n' }, { 'ExportRoot', {} }, { 'ExportRoot', true } }
for _, args in ipairs(arguments) do
  local ok, result = pcall(vim.fn.menu_info, unpack(args))
  rows[#rows + 1] = { args = args, ok = ok, result = result }
end
-- Exercise the metadata builtins directly, with real Native container/GC services.
for _, command in ipairs({
  'amenu ExportRoot.&Unicode한<TAB>Alt-U echo unicode',
  'nmenu <script> ExportRoot.Script echo script',
  'nmenu ExportRoot.Escaped\\.Dot echo escaped',
  'nmenu disable ExportRoot.Alpha',
  'menutranslate &Translated &Traduit',
  'nmenu &Translated.&Leaf echo translated',
}) do run(command) end
local paths = { '', 'ExportRoot', 'ExportRoot.Alpha', 'ExportRoot.&Alpha',
  'ExportRoot.Empty', 'ExportRoot.Script', 'ExportRoot.Branch',
  'ExportRoot.Branch.Visual', 'ExportRoot.Terminal', 'ExportRoot.Tip',
  'ExportRoot.Unicode한', 'ExportRoot.Escaped\\.Dot', 'Translated.Leaf',
  'Traduit.Leaf', 'PopUp', ']Hidden', 'Missing', 'ExportRoot.Alpha.More',
  'ExportRoot.', '1.Item', '2.Item' }
local selectors = { '', 'n', 'v', 'x', 's', 'o', 'i', 'c', 'tl', 't', 'a', '!',
  'invalid', 'normal', 'terminal', 'vv', 'T', ' ', 'n!', 'xmenu' }
for _, path in ipairs(paths) do
  for _, mode in ipairs(selectors) do
    for _, fn in ipairs({ 'menu_info', 'menu_get' }) do
      local ok, result = pcall(vim.fn[fn], path, mode)
      rows[#rows + 1] = { fn = fn, path = path, mode = mode, ok = ok, result = result }
    end
  end
end
for _, path in ipairs(paths) do
  local ok, result = pcall(vim.fn.menu_info, path)
  rows[#rows + 1] = { fn = 'menu_info', default = true, path = path, ok = ok, result = result }
end
for _, mode in ipairs({0,1,2,-1,true,false,{},vim.NIL}) do
  local ok, result = pcall(vim.fn.menu_info, 1, mode)
  rows[#rows + 1] = { numeric_alias = true, mode = mode, ok = ok, result = result }
end
run('menutranslate clear')
for _, command in ipairs({ 'menu ', 'nmenu ', 'amenu ', 'unmenu ', 'nunmenu ',
  'emenu ', 'popup ', 'tearmenu ', 'menu 10.20 ', 'menu enable ', 'menu disable ',
  'menu ExportRoot.', 'emenu ExportRoot.', 'menu ExportRoot.Branch.',
  'menu Missing.', 'menu ExportRoot.Alpha.', 'menu ExportRoot.Escaped\\.',
  'nunmenu ExportRoot.', 'tlunmenu ExportRoot.', 'menu Translated.',
  'menu Traduit.', 'menu ExportRoot. echo rhs', 'popup ExportRoot.',
  'menu ExportRoot.\\ ', 'menu ExportRoot.Branch..' }) do
  local ok, result = pcall(vim.fn.getcompletion, command, 'cmdline')
  rows[#rows + 1] = { completion = command, ok = ok, result = result }
end
for _, command in ipairs({ 'menu', 'nmenu', 'vmenu', 'imenu', 'tlmenu', 'tmenu',
  'menu ExportRoot', 'nmenu ExportRoot', 'menu ExportRoot.Empty',
  'nmenu ExportRoot.Script', 'menu ExportRoot.Branch', 'menu ]Hidden',
  'menu PopUp', 'menu Translated', 'menu Traduit', 'menu Missing',
  'imenu ExportRoot.Alpha', 'menu ExportRoot.Alpha.More' }) do
  local ok, result = pcall(vim.api.nvim_exec2, command, {output=true})
  rows[#rows + 1] = { listing = command, ok = ok, result = result }
end
-- Isolated menu command execution; inspect state/output rather than driving UI.
run('nmenu ExecRoot.Leaf :let g:menu_exec_hit = get(g:, "menu_exec_hit", 0) + 1<CR>')
run('nmenu ExecRoot.Nop <Nop>')
run('nnoremenu <silent> ExecRoot.Silent :let g:menu_exec_silent = 42<CR>')
vim.g.menu_exec_hit = 0
run('emenu ExecRoot.Leaf')
run('emenu n ExecRoot.Leaf')
run('emenu n   ExecRoot.Leaf')
run('emenu n ExecRoot.Nop')
run('emenu n ExecRoot.Silent')
rows[#rows + 1] = { executed = vim.g.menu_exec_hit, silent = vim.g.menu_exec_silent, mode = vim.fn.mode(), cursor = vim.api.nvim_win_get_cursor(0) }
assert(vim.g.menu_exec_hit == 3 and vim.g.menu_exec_silent == 42)
for _, command in ipairs({ 'emenu v ExecRoot.Leaf', 'emenu s ExecRoot.Leaf',
  'emenu o ExecRoot.Leaf', 'emenu i ExecRoot.Leaf', 'emenu c ExecRoot.Leaf',
  'emenu t ExecRoot.Leaf', 'emenu q ExecRoot.Leaf', 'emenu Missing',
  'emenu ExecRoot', 'emenu n ExecRoot.Leaf.More' }) do
  local ok, result = pcall(vim.api.nvim_exec2, command, {output=true})
  assert(not ok, command .. ': expected error')
  rows[#rows + 1] = { execution = command, ok = ok, result = result }
end
run('aunmenu *')
run('menutranslate clear')
local commands = {
  'menu <script> <silent> <special> 10.20 RegistryRoot.Script echo script',
  'amenu 30.40 RegistryRoot.All echo all',
  'amenu RegistryRoot.Nop <nOp>',
  'nmenu icon=ignored\\ file 20.60 RegistryRoot.Icon echo icon',
  'nmenu 20.10 RegistryRoot.Before echo before',
  'nmenu 20.10 RegistryRoot.Equal echo equal',
  'nmenu 20.80 RegistryRoot.After echo after',
  'nmenu RegistryRoot.Nested.Leaf echo leaf',
  'nmenu RegistryRoot.&Mnemonic<TAB>Ctrl-M echo mnemonic',
  'nmenu RegistryRoot.&&Ampersand echo ampersand',
  'nmenu RegistryRoot.Escaped\\.Dot echo dot',
  'tmenu RegistryRoot.Tooltip literal <C-A> text',
  'nmenu PopUp.Leaf echo popup',
  'nmenu disable RegistryRoot.All',
  'vmenu enable RegistryRoot.All',
  'menutranslate &English &Traduit',
  'nmenu &English.&Item echo translated',
  'nmenu RegistryRoot.Script echo replacement',
  'menu! RegistryRoot.InsertOnly echo insert',
  'nnoremenu <silent> RegistryRoot.NoRemap <C-A><Esc>',
  'nmenu <silent> <script> <silent> 0.0 RegistryRoot.ZeroPriority echo zero',
  'nmenu 10.20.30.40.50.60.70.80.90.100 RegistryRoot.Deep.A.B.C.D.E.F.G.H.I.J echo deep',
  'nmenu icon=é\\ file 40.70 RegistryRoot.UnicodeIcon echo unicode',
  'nmenu RegistryRoot.Script',
  'nmenu',
  'nmenu disable *',
  'nmenu enable *',
  'amenu PopUp.Leaf echo popup all',
  'amenu disable PopUp.Leaf',
  'amenu enable PopUp.Leaf',
  'aunmenu PopUp.Leaf',
}
for _, command in ipairs(commands) do
  run(command)
  rows[#rows + 1] = { registry = command, tree = vim.fn.menu_get('', 'a'), info = vim.fn.menu_info('RegistryRoot', 'a') }
end
for _, command in ipairs({ 'nmenu Bare echo invalid',
  'nmenu Invalid.<TAB>Accel echo invalid', 'nmenu Invalid.-separator-.Leaf echo invalid',
  'nmenu RegistryRoot.Nested echo invalid', 'nmenu RegistryRoot.Script.More echo invalid',
  'nmenu .Leading echo invalid', 'nmenu disable RegistryRoot.All trailing',
  'nunmenu RegistryRoot.All trailing' }) do
  local ok, result = pcall(vim.api.nvim_exec2, command, {output=true})
  assert(not ok, command .. ': expected registration error')
  rows[#rows + 1] = { registry_error = command, result = result, tree = vim.fn.menu_get('', 'a') }
end
run('nunmenu RegistryRoot.Script')
run('aunmenu RegistryRoot.Nested')
rows[#rows + 1] = { after_remove = vim.fn.menu_get('', 'a') }
run('menutranslate clear')
run('aunmenu *')
vim.fn.writefile({ vim.json.encode(rows) }, assert(os.getenv('REOVIM_REPORT')))
vim.cmd('qa!')
