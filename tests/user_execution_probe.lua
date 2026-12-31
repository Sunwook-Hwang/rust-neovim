local rows = {}
local function execute(input, key)
  local ok, result = pcall(vim.api.nvim_exec2, input, { output = true })
  rows[#rows + 1] = { input = input, ok = ok, result = result, value = vim.g[key] }
end
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'one', 'two', 'three', 'four', 'five' })
vim.cmd([=[command! -nargs=* -bang -range -register RustExec let g:RustExec = [<q-args>, <bang>0, <line1>, <line2>, <range>, <count>, <q-reg>, <q-mods>, '<lt>']]=])
for _, input in ipairs({ 'RustExec', 'RustExec hello world', '2,3RustExec! a foo bar', 'silent keepjumps RustExec é 한글', 'RustExec foo\\ bar' }) do execute(input, 'RustExec') end
vim.cmd([=[command! -nargs=* RustExecF let g:RustExecF = [<f-args>]]=])
for _, input in ipairs({ 'RustExecF', 'RustExecF one two', 'RustExecF foo\\ bar é 한글' }) do execute(input, 'RustExecF') end
vim.cmd([=[command! -nargs=1 RustExecOne let g:RustExecOne = <q-args>]=])
execute('RustExecOne one two', 'RustExecOne')
vim.cmd([=[command! -buffer RustExecLocal let g:RustExecLocal = 'local']=])
execute('RustExecLocal', 'RustExecLocal')
vim.cmd([=[command! -keepscript RustExecKeep let g:RustExecKeep = 'kept']=])
execute('RustExecKeep', 'RustExecKeep')
vim.cmd([=[command! RustExecSelf command! RustExecSelf let g:RustExecSelf = 'new' | let g:RustExecSelf = 'old']=])
execute('RustExecSelf', 'RustExecSelf')
execute('RustExecSelf', 'RustExecSelf')
vim.cmd([=[command! RustExecGrow for i in range(1,20) | execute 'command! RustExecNew' . i . ' echo ' . i | endfor | let g:RustExecGrow = 'done']=])
execute('RustExecGrow', 'RustExecGrow')
local events = {}
vim.api.nvim_create_user_command('RustExecLua', function(opts)
  events[#events + 1] = { args = opts.args, fargs = opts.fargs, bang = opts.bang, line1 = opts.line1, line2 = opts.line2, range = opts.range }
  vim.api.nvim_del_user_command('RustExecLua')
  vim.api.nvim_create_user_command('RustExecLua', function() events[#events + 1] = { replacement = true } end, {})
end, { nargs = '*', bang = true, range = true })
execute('2,3RustExecLua! foo bar', 'RustExecLua')
execute('RustExecLua', 'RustExecLua')
rows[#rows + 1] = { lua_events = events }
vim.cmd('comclear')
local file = assert(io.open(os.getenv('REOVIM_REPORT'), 'w'))
file:write(vim.json.encode(rows)); file:close()
vim.cmd('qa!')
