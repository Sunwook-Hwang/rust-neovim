local root=assert(os.getenv('REOVIM_TAG_FIXTURE'))
vim.cmd('edit '..vim.fn.fnameescape(root..'/a.c'));vim.o.tags=root..'/tags';vim.o.tagfunc='';local rows={}
for _,n in ipairs({0,1,19,20})do for _,idx in ipairs({0,1,10,21})do
 local items={};for i=1,n do items[i]={tagname=i%2==0 and '目录' or ('alpha'..string.rep('x',i)),matchnr=i,from={vim.api.nvim_get_current_buf(),1,1,0},bufnr=vim.api.nvim_get_current_buf()}end
 vim.fn.settagstack(0,{items=items,curidx=idx},'r');rows[#rows+1]=vim.fn.execute('tags')
end end
for _,pattern in ipairs({'alpha','beta','目录','.*','missing','['})do
 local ok,e=pcall(vim.cmd,'silent ltag /'..pattern);rows[#rows+1]={ok,e};rows[#rows+1]=vim.fn.getloclist(0,{items=0,title=0,idx=0})
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
