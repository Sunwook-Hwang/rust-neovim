local ffi=require('ffi');ffi.cdef[[void reovim_qf_help_fixture(int,int,const char *);]]
local lib=ffi.load(vim.env.REOVIM_HELP_LIBRARY)
local function call(local_list,pattern) lib.reovim_qf_help_fixture(tonumber(vim.env.REOVIM_HELP_MODE),local_list,pattern)end
jit.off(call,true)
local rows={};vim.o.rtp=vim.env.REOVIM_HELP_RTP;vim.o.hidden=true;vim.o.cpo='aABceFs'
local function save(label)
 local q=vim.fn.getqflist({all=1});local l=vim.fn.getloclist(0,{all=1})
 for _,v in ipairs({q,l})do v.id=nil;v.winid=nil;v.qfbufnr=nil;v.filewinid=nil
  for _,i in ipairs(v.items or {})do i.file=i.bufnr~=0 and vim.fn.fnamemodify(vim.fn.bufname(i.bufnr),':t') or '';i.bufnr=nil end
 end
 rows[#rows+1]={label=label,global=q,location=l,cpo=vim.o.cpo,error=vim.v.errmsg,line=vim.fn.line('.'),help=vim.bo.buftype=='help'}
end
for _,engine in ipairs({1,2})do
 vim.o.regexpengine=engine
 for _,pattern in ipairs({'NEEDLE','NEEDLE@en','NEEDLE@EN','NEEDLE@ja','NEEDLE@fr','NO_MATCH','\\(','界','é','long','TAIL','^NEEDLE'})do
  for local_list=0,1 do vim.v.errmsg='';call(local_list,pattern);save(engine..':'..local_list..':'..pattern)end
 end
end
for _,change in ipairs({"vim.o.cpo='a'","vim.o.cpo=''","vim.fn.setloclist(0,{},'f')"})do
 vim.cmd('autocmd QuickFixCmdPost * lua '..change)
 for local_list=0,1 do vim.v.errmsg='';call(local_list,'NEEDLE');save(change..':'..local_list)end
 vim.cmd('autocmd! QuickFixCmdPost')
end
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
