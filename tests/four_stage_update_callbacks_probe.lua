-- Production buffer notifications: compaction, callback append/reentry and undo.
local rows={}
for _,mode in ipairs({'keep','remove_first','remove_last','append'})do
 for _,utf in ipairs({false,true})do
  local b=vim.api.nvim_create_buf(false,true);vim.api.nvim_set_current_buf(b)
  local events={};local count={0,0,0};local appended=false
  local function attach(index)
   assert(vim.api.nvim_buf_attach(b,false,{utf_sizes=utf,
    on_lines=function(...)count[index]=count[index]+1;events[#events+1]={'lines',index,{...}};if mode=='append'and index==1 and not appended then appended=true;attach(3)end;return (mode=='remove_first'and index==1)or(mode=='remove_last'and index==2)end,
    on_bytes=function(...)events[#events+1]={'bytes',index,{...}}end,
    on_changedtick=function(...)events[#events+1]={'tick',index,{...}}end,
    on_detach=function(...)events[#events+1]={'detach',index,{...}}end}))
  end
  attach(1);attach(2)
  for _,text in ipairs({'abc','한🙂é','','last'})do vim.fn.setline(1,text)end
  vim.cmd('silent undo');vim.cmd('silent redo')
  assert(count[1]>0 and count[2]>0);if mode=='remove_first'then assert(count[1]==1)end;if mode=='remove_last'then assert(count[2]==1)end;if mode=='append'then assert(count[3]>0)end
  local lines=vim.api.nvim_buf_get_lines(b,0,-1,true);vim.api.nvim_buf_delete(b,{force=true})
  rows[#rows+1]={mode=mode,utf_sizes=utf,events=events,count=count,lines=lines}
 end
end
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT)
