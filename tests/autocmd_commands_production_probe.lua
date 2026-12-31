local rows={};local a=vim.api;vim.o.swapfile=false
vim.cmd('function! AutocmdProdHandler(arg)\nreturn 1\nendfunction')
local group=a.nvim_create_augroup('prod-autocmd-contract',{clear=true})
local function reset()
 vim.cmd('augroup END');a.nvim_create_augroup('prod-autocmd-contract',{clear=true})
 a.nvim_create_autocmd({'User','BufEnter'},{group=group,pattern={'*.c','*.h'},command='echo 1',desc='command description'})
 a.nvim_create_autocmd('User',{group=group,pattern='*.c',callback='AutocmdProdHandler',desc='function description'})
 a.nvim_create_autocmd('User',{group=group,pattern='目录/*.c',command='echo "尾"',desc=string.rep('长',50)})
 a.nvim_create_autocmd('User',{group=group,buffer=a.nvim_get_current_buf(),command='echo 3',once=true,nested=true})
end
local function record(name,fn)local ok,v=pcall(fn);rows[#rows+1]={name,ok,v==nil and vim.NIL or v}end
local function attempt(fn)local ok,v=pcall(fn);return {ok,v==nil and vim.NIL or v}end
for _,command in ipairs({'autocmd prod-autocmd-contract User','autocmd prod-autocmd-contract User *.c','autocmd prod-autocmd-contract User *.c,*.h','autocmd prod-autocmd-contract User <buffer>','autocmd prod-autocmd-contract User ,,,','autocmd prod-autocmd-contract','autocmd prod-autocmd-contract User 目录/*.c','autocmd prod-autocmd-contract User *.c echo 2','autocmd! prod-autocmd-contract User *.c','autocmd! prod-autocmd-contract User','autocmd prod-autocmd-contract User $REOVIM_CMD_PATTERN echo 2','autocmd prod-autocmd-contract User ~/fixture echo 2','autocmd prod-autocmd-contract User *.c ++once ++nested echo 2','autocmd prod-autocmd-contract User *.c nested echo 2','autocmd prod-autocmd-contract User *.c ++once ++once echo 2','autocmd prod-autocmd-contract User *.c ++nested nested echo 2','autocmd prod-autocmd-contract User *.c echo <sfile>','autocmd prod-autocmd-contract Unknown *.c','autocmd * *.c echo 2','autocmd | let g:autocmd_cmd_next=27','autocmd prod-autocmd-contract User | let g:autocmd_cmd_next=28','autocmd prod-autocmd-contract User a\\ b echo 2'})do
 for _,verbose in ipairs({0,1})do record(command..' verbose'..verbose,function()
  reset();vim.o.verbose=verbose;vim.g.autocmd_cmd_next=0;vim.v.errmsg='';local result=attempt(function()return vim.fn.execute(command)end);vim.o.verbose=0
  return {result,vim.v.errmsg,vim.g.autocmd_cmd_next,a.nvim_get_autocmds({group=group})}
 end)end
end
for _,text in ipairs({'autocmd ','autocmd prod','autocmd prod-autocmd-contract','autocmd prod-autocmd-contract ','autocmd prod-autocmd-contract Bu','autocmd BufEnter,Us','autocmd User ','autocmd User *.c ','autocmd User a\\ b ','doautocmd User ','augroup ','augroup prod'})do record('completion '..text,function()reset();return vim.fn.getcompletion(text,'cmdline')end)end
for _,command in ipairs({'augroup','augroup prod-autocmd-contract','augroup END','augroup prod-new','augroup! prod-new','augroup! missing-prod','augroup!','augroup! prod-autocmd-contract'})do record('group '..command,function()reset();local result=attempt(function()return vim.fn.execute(command)end);vim.cmd('augroup END');return {result,attempt(function()return a.nvim_get_autocmds({group=group})end)}end)end
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
