local rows={};local ns=vim.api.nvim_create_namespace('round32-qf')
local base=vim.api.nvim_get_current_buf();vim.api.nvim_buf_set_name(base,'round32.c');vim.api.nvim_buf_set_lines(base,0,-1,false,{'one','two','three'})
local parent=vim.api.nvim_get_current_win();vim.api.nvim_create_autocmd('BufReadPost',{pattern='quickfix',callback=function()end})
for _,count in ipairs({1,8,64})do for _,kind in ipairs({'ascii','unicode','newline'})do for _,display in ipairs({false,true})do
 local text=kind=='ascii'and 'short diagnostic'or kind=='unicode'and '한글 é🙂'or 'before\n  after\n\t last'
 local items={};for i=1,count do items[i]={bufnr=base,lnum=i%3+1,col=1,text=text,type='E'}end
 local what={items=items,title='round32'};assert(vim.fn.setqflist({},' ',what)==0)
 if display then vim.cmd('copen')end
 local q=vim.fn.getqflist({qfbufnr=1});local b=q.qfbufnr;local ticks=0;local observing=true
 if display then assert(vim.api.nvim_buf_attach(b,false,{on_lines=function()if not observing then return true end;ticks=ticks+1 end}));vim.api.nvim_buf_set_extmark(b,ns,0,0,{end_row=1})end
 local times={};local iterations=count==64 and 80 or 300
 for sample=1,5 do
  collectgarbage('collect');local t=vim.uv.hrtime()
  for _=1,iterations do assert(vim.fn.setqflist({},'r',what)==0)end
  times[#times+1]=(vim.uv.hrtime()-t)/iterations
 end
 local actual=vim.fn.getqflist({items=1,size=1});assert(actual.size==count)
 local lines=display and vim.api.nvim_buf_get_lines(b,0,-1,false)or {}
 rows[#rows+1]={condition=table.concat({count,kind,tostring(display)},'/'),ns=times,iterations=iterations,items=actual.items,lines=lines,ticks=ticks}
 observing=false;if display then vim.cmd('cclose')end;vim.api.nvim_set_current_win(parent);vim.fn.setqflist({},'f',vim.empty_dict())
end end end
vim.fn.writefile({vim.json.encode(rows)},vim.env.BENCH_RESULT)
