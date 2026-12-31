local ffi=require('ffi');ffi.cdef[[int reovim_qf_dummy_fixture(int,int,const char *);const char *reovim_qf_dummy_fixture_dir(void);]]
local lib=ffi.load(vim.env.REOVIM_DUMMY_LIBRARY)
local function call(op,name) return lib.reovim_qf_dummy_fixture(tonumber(vim.env.REOVIM_DUMMY_MODE),op,name)end
jit.off(call,true)
local rows={};local root=vim.env.REOVIM_DUMMY_ROOT;vim.o.swapfile=false;vim.o.hidden=true
local function save(label,value)
 local buffers={};for _,b in ipairs(vim.fn.getbufinfo())do buffers[#buffers+1]={name=vim.fn.fnamemodify(b.name,':t'),loaded=b.loaded,listed=b.listed,hidden=b.hidden,linecount=b.linecount,windows=#b.windows,changed=b.changed}end
 rows[#rows+1]={label=label,value=value,cwd=vim.fn.getcwd(),localdir=vim.fn.haslocaldir(),buffers=buffers,name=vim.fn.fnamemodify(vim.fn.bufname('%'),':t'),windows=#vim.api.nvim_list_wins()}
end
for _,suffix in ipairs({'a.swp','a.swo','pw','wp','a.swn','file.txt'})do save(suffix,call(0,suffix))end
for _,localdir in ipairs({false,true})do
 vim.cmd((localdir and 'lcd ' or 'cd ')..root..'/sub');save('restore '..tostring(localdir),call(1,root))
end
for _,op in ipairs({2,3,4})do
 for _,name in ipairs({'one.txt','missing.txt','changed.txt','switches.txt','windows.txt'})do
  vim.cmd('cd '..root)
  if name=='changed.txt' then vim.cmd('autocmd BufReadPost changed.txt lcd sub')
  elseif name=='switches.txt' then vim.cmd('autocmd BufReadPost switches.txt edit replacement.txt')
  elseif name=='windows.txt' then vim.cmd('autocmd BufReadPost windows.txt split')end
  local value=call(op,name);save(op..':'..name,value);rows[#rows].resulting_directory=ffi.string(lib.reovim_qf_dummy_fixture_dir())
  vim.cmd('autocmd! BufReadPost');vim.cmd('silent! only!')
 end
end
save('current buffer stack safety',call(6,''))
vim.fn.setqflist({},' ',{items={{filename='one.txt',lnum=1,text='entry'}}});vim.cmd('copen');vim.cmd('cclose')
vim.cmd('split');vim.fn.setloclist(0,{},' ',{items={{filename='one.txt',lnum=1,text='entry'}}});vim.cmd('lopen');vim.cmd('lclose')
-- Execute the original EXITFREE body once at the end; no editor commands that need lists follow.
save('exitfree',call(5,''))
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
