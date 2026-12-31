-- :compiler {name} sources only compiler/{name}.vim and compiler/{name}.lua
-- from 'runtimepath' (all .vim files of a directory before its .lua files).
-- Files with another extension are not compiler plugins. The :filetype
-- commands use the same host callback and must keep sourcing their files.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local root = vim.fn.getcwd() .. '/probe_runtime'
local function write(path, lines)
  vim.fn.mkdir(vim.fn.fnamemodify(root .. '/' .. path, ':h'), 'p')
  vim.fn.writefile(lines, root .. '/' .. path)
end
local function vim_file(tag, compiler)
  local lines = {("call add(g:probe_log, '%s')"):format(tag)}
  if compiler then
    lines[#lines + 1] = ("let g:current_compiler = '%s'"):format(compiler)
    lines[#lines + 1] = 'CompilerSet errorformat=%f:%l:' .. tag:gsub('[^%w]', '')
  end
  return lines
end
write('a/compiler/both.vim', vim_file('a/both.vim', 'both'))
write('a/compiler/both.lua', {"vim.fn.add(vim.g.probe_log_lua, 'a/both.lua')", "table.insert(_G.probe_lua, 'a/both.lua')"})
write('a/compiler/both.txt', vim_file('a/both.txt'))
write('a/compiler/both.vim.orig', vim_file('a/both.vim.orig'))
write('a/compiler/textonly.txt', vim_file('a/textonly.txt', 'textonly'))
write('a/compiler/luaonly.lua', {"table.insert(_G.probe_lua, 'a/luaonly.lua')", "vim.g.current_compiler = 'luaonly'"})
write('a/compiler/README.txt', {'This is not a script.'})
write('b/compiler/both.vim', vim_file('b/both.vim', 'both'))
write('b/compiler/second.vim', vim_file('b/second.vim', 'second'))
for _, name in ipairs({'filetype.vim', 'filetype.lua', 'ftplugin.vim', 'indent.vim', 'ftoff.vim', 'ftplugof.vim', 'indoff.vim'}) do
  if name:match('lua$') then
    write('a/' .. name, {("table.insert(_G.probe_lua, 'a/%s')"):format(name)})
  else
    write('a/' .. name, vim_file('a/' .. name))
  end
  write('b/' .. name:gsub('%.lua$', '.vim'), vim_file('b/' .. name:gsub('%.lua$', '.vim')))
end
vim.o.runtimepath = root .. '/a,' .. root .. '/b'
local commands = {
  'compiler both', 'compiler! both', 'compiler textonly', 'compiler! textonly', 'compiler luaonly', 'compiler second',
  'compiler README', 'compiler README.txt', 'compiler nosuch', 'compiler *', 'compiler! bo*', 'compiler both.vim', 'compiler',
  'filetype on', 'filetype plugin indent on', 'filetype plugin on', 'filetype indent on', 'filetype detect',
  'filetype plugin indent off', 'filetype off', 'filetype',
}
for _, command in ipairs(commands) do
  record(command, function()
    vim.g.probe_log = {}
    vim.g.probe_log_lua = {}
    _G.probe_lua = {}
    vim.g.current_compiler = nil
    vim.b.current_compiler = nil
    vim.cmd('set errorformat& | setlocal errorformat<')
    vim.v.errmsg = ''
    local result = {pcall(vim.api.nvim_exec2, command, {output = true})}
    local text = vim.inspect(result):gsub(vim.pesc(root), '<root>')
    return {text, vim.v.errmsg:gsub(vim.pesc(root), '<root>'), vim.g.probe_log, _G.probe_lua,
      vim.g.current_compiler or false, vim.b.current_compiler or false, vim.go.errorformat, vim.bo.errorformat}
  end)
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
