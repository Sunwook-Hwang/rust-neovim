-- A UI event callback that enabled ext_messages (vim.ui_attach) receives
-- "msg_show" for every message. Messages that never set a kind (":file",
-- "N fewer lines", search wrap, ...) are sent with an empty kind string whose
-- data pointer is NULL; the dispatcher has to compare that kind against its
-- list of kinds without reading through the pointer.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local namespace = vim.api.nvim_create_namespace('ext_messages_kind_probe')
local function events(script)
  local seen = {}
  vim.ui_attach(namespace, {ext_messages = true}, function(name, ...)
    if name == 'msg_show' then
      local kind, content, replace_last, history, append = ...
      seen[#seen + 1] = {name, kind, content, replace_last, history, append}
    elseif name:match('^msg') then
      seen[#seen + 1] = {name, ...}
    end
  end)
  local result = {pcall(vim.api.nvim_exec2, script, {})}
  vim.cmd('redraw')
  vim.ui_detach(namespace)
  return {result, seen, vim.fn.execute('messages'), vim.v.statusmsg, vim.v.errmsg}
end
local scripts = {
  'file', 'file!', 'set shortmess-=F | file', 'execute "normal! \\<C-g>"', 'execute "normal! 2\\<C-g>"', 'execute "normal! g\\<C-g>"',
  'echo "one"', 'echon "one"', 'echomsg "one"', 'echoerr "one"', 'echo "one" | file', 'file | echo "two"',
  'delete', '2,3delete', 'undo', 'delete | undo | redo', 'yank', '1,3yank', 'put', '1,3yank | put', '%substitute/o/0/g', 'substitute/zzz/0/',
  '1,3>', '%join', '1,2move $', '1,2copy $', 'global/one/delete', 'global/zzz/delete', 'execute "normal! n"', 'execute "normal! nnn"',
  'set nowrapscan | execute "normal! nnn"', 'execute "normal! /zzz\\<CR>"', 'set ts?', 'set ts? sw?', 'file | echo 1', '=', 'ascii', 'registers a',
  'marks a', 'buffers', 'changes', 'jumps', 'undolist', 'messages', 'let g:ext_messages_kind_probe = 1 | let g:ext_messages_kind_probe',
  'syntax spell', 'syntax case', 'highlight Normal', 'nope', 'buffer 99', 'only', 'new | only', 'earlier 10', 'later 10', 'normal! x',
  'lua print("one")', 'lua vim.notify("one")', 'verbose set ts?', 'silent file', 'unsilent file', 'file | file',
}
for _, script in ipairs(scripts) do
  record(script, function()
    vim.cmd('silent! only! | silent! %bwipeout! | set all& | set noswapfile nomore report=0 | messages clear')
    vim.fn.setline(1, {'one two', 'three', 'four five six', 'one more', 'last'})
    vim.fn.setreg('a', 'text'); vim.fn.setreg('/', 'one')
    vim.cmd('messages clear | redraw!')
    vim.v.statusmsg = ''; vim.v.errmsg = ''
    return events(script)
  end)
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
