local root=assert(os.getenv('REOVIM_TAG_FIXTURE'));local rows={}
local function snapshot()
 local windows={};for _,w in ipairs(vim.api.nvim_list_wins())do windows[#windows+1]={vim.api.nvim_buf_get_name(vim.api.nvim_win_get_buf(w)),vim.api.nvim_win_get_cursor(w),vim.wo[w].previewwindow}end
 return {windows,vim.fn.gettagstack(0),vim.o.ignorecase,vim.o.smartcase,vim.o.wrapscan,vim.fn.getreg('/'),vim.v.hlsearch}
end
local cpos=os.getenv('REOVIM_CPO')=='repeat' and {'aABceFs','aABceFst'} or {os.getenv('REOVIM_CPO')}
local ics=os.getenv('REOVIM_IC')=='repeat' and {false,true} or {os.getenv('REOVIM_IC')=='1'}
for _,cpo in ipairs(cpos)do for _,ic in ipairs(ics)do
 vim.cmd('silent! tabonly!');vim.cmd('silent! only!');vim.cmd('silent! %bwipeout!');vim.cmd('edit '..vim.fn.fnameescape(root..'/a.c'));vim.o.tags=root..'/tags';vim.o.tagfunc='';vim.o.cpoptions=cpo;vim.o.ignorecase=ic;vim.o.smartcase=true;vim.o.wrapscan=false;vim.fn.settagstack(0,{items={}},'r');vim.fn.setreg('/','initial')
 for _,cmd in ipairs({'silent tag alpha','silent tnext','silent tprevious','silent 2tag alpha','silent tfirst','silent tlast','silent 9tnext','silent tprevious','silent! ltag alpha','silent pop','silent tag beta','silent pop','silent tag 目录','silent tag missing','silent! ptag alpha','silent! pclose','silent stag alpha','silent! close','silent tab tag alpha','silent tabclose'})do
  local ok,e=pcall(vim.cmd,cmd);rows[#rows+1]={ok,e,snapshot()}
 end
end end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
