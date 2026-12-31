
local root=assert(os.getenv('REOVIM_TAG_FIXTURE'))
vim.o.tagfunc='';vim.o.taglength=0
vim.cmd('edit '..vim.fn.fnameescape(root..'/nested/deep/buf.c'))
local rows={}
for _,rtp in ipairs({'',root..'/runtime1',root..'/runtime1,'..root..'/runtime2'})do
 vim.o.runtimepath=rtp
 for _,help in ipairs({false,true})do
  vim.bo.buftype=help and 'help' or ''
  for _,hf in ipairs({'',root..'/runtime1/doc/help.txt',root..'/fallback/help.txt'})do
   vim.o.helpfile=hf
   for _,tags in ipairs({'','tags','missing,tags','other/tags,tags','a\\ b/tags','a\\,b/tags','tags;','nested/tags;'})do
    for _,localopt in ipairs({false,true})do
     vim.o.tags=tags;vim.bo.tags=localopt and tags or ''
     for _,pattern in ipairs({'alpha','^a','^目录'})do
      rows[#rows+1]={rtp,help,hf,tags,localopt,pattern,vim.fn.taglist(pattern)}
     end
    end
   end
  end
 end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
