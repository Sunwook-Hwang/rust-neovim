-- Actual edit -> notifications -> syntax -> decorations -> grid/UI parent.
local root=vim.fs.dirname(vim.fs.dirname(debug.getinfo(1,'S').source:sub(2)))
package.path=root..'/upstream/neovim/?.lua;'..root..'/build/reovim/?.lua;'..package.path
local n=require('test.functional.testnvim')();n.clear()
n.api.nvim_ui_attach(160,50,{rgb=true,ext_linegrid=true})
local report=n.exec_lua([=[
 vim.o.swapfile=false;vim.o.laststatus=0;vim.o.showtabline=0;vim.o.showmode=false
 local rows={};local ns=vim.api.nvim_create_namespace('four-integrated')
 for _,background in ipairs({false,true})do
  for _,active in ipairs({false,true})do
   for _,input in ipairs({'ascii','unicode','long'})do
    vim.cmd('enew!');local b=vim.api.nvim_get_current_buf();vim.bo.undolevels=1000
    local text=input=='ascii'and'alpha other beta' or(input=='unicode'and'a한글 alpha é🙂'or('alpha beta '):rep(100))
    local lines={};for i=1,120 do lines[i]=text end;vim.api.nvim_buf_set_lines(b,0,-1,true,lines)
    vim.cmd('syntax clear');vim.cmd('syntax keyword RWord alpha beta 한글 é');vim.cmd('highlight RWord guifg=#11cc44')
    vim.api.nvim_set_hl(0,'FourBG',{bg='#223344'});vim.wo.winhighlight=background and'Normal:FourBG'or'';vim.wo.wrap=false;vim.wo.cursorline=false
    local calls,bytes=0,0
    if active then assert(vim.api.nvim_buf_attach(b,false,{utf_sizes=true,on_lines=function()calls=calls+1 end,on_bytes=function()bytes=bytes+1 end}))end
    for i=0,119,3 do vim.api.nvim_buf_set_extmark(b,ns,i,0,{virt_text={{'!','ErrorMsg'}},virt_text_pos='eol',hl_group='ErrorMsg',end_col=math.min(4,#text)})end
    vim.cmd('redraw!')
    local iterations=200;local t=vim.uv.hrtime()
    for i=1,iterations do local row=(i%35)+1;vim.api.nvim_buf_set_text(b,row,0,row,1,{i%2==0 and'A'or'B'});vim.api.nvim_win_set_cursor(0,{row+1,0});vim.cmd('redraw')end
    local ns_elapsed=(vim.uv.hrtime()-t)/iterations
    if active then assert(calls==iterations and bytes==iterations)end
    local cells={};for y=1,40,7 do for x=1,100,11 do cells[#cells+1]={vim.fn.screenstring(y,x),vim.fn.screenattr(y,x)}end end
    rows[#rows+1]={input=input,active=active,background=background,ns=ns_elapsed,calls=calls,bytes=bytes,cells=cells,lines=vim.api.nvim_buf_get_lines(b,0,-1,true),cursor=vim.api.nvim_win_get_cursor(0),extmarks=vim.api.nvim_buf_get_extmarks(b,ns,0,-1,{details=true})}
   end
  end
 end
 return rows
]=]);n.get_session():close()
local f=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));f:write(vim.json.encode(report));f:close();os.exit(0)
