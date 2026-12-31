-- Exercise float placement and viewport calculation with actual RPC UIs attached.
local root=vim.fs.dirname(vim.fs.dirname(debug.getinfo(1,'S').source:sub(2)))
local binary=assert(os.getenv('NVIM_PRG'))
local build=vim.fs.dirname(vim.fs.dirname(binary))
package.path=root..'/upstream/neovim/?.lua;'..build..'/?.lua;'..root..'/build/reovim/?.lua;'..package.path
local n=require('test.functional.testnvim')()
local report={}
for _,multigrid in ipairs({false,true}) do
 n.clear()
 n.api.nvim_ui_attach(120,40,{rgb=true,ext_linegrid=true,ext_multigrid=multigrid})
 report[#report+1]=n.exec_lua([[
  local report={}
  local lines={}
  for i=1,120 do lines[i]=('line %03d 한글🙂 '):format(i)..('abcdefgh '):rep(30) end
  vim.api.nvim_buf_set_lines(0,0,-1,false,lines)
  vim.o.laststatus=3;vim.o.showtabline=2;vim.o.cmdheight=1
  vim.cmd('vsplit | split | redraw!')
  local parent=vim.api.nvim_get_current_win()
  local buffer=vim.api.nvim_get_current_buf()
  for _,relative in ipairs({'editor','win','laststatus','tabline'}) do
   for _,anchor in ipairs({'NW','NE','SW','SE'}) do
    local config={relative=relative,anchor=anchor,row=4.5,col=13.5,width=15,height=4,border='single',zindex=60}
    if relative=='win' then config.win=parent;config.bufpos={4,3} end
    local window=vim.api.nvim_open_win(buffer,false,config)
    vim.cmd('redraw!')
    report[#report+1]={relative,anchor,vim.api.nvim_win_get_position(window),vim.fn.getwininfo(window)}
    local update={relative=relative,zindex=200,row=-2,col=500,fixed=true}
    if relative=='win' then update.win=parent end
    vim.api.nvim_win_set_config(window,update)
    vim.cmd('redraw!')
    report[#report+1]={vim.api.nvim_win_get_position(window),vim.fn.getwininfo(window)}
    vim.api.nvim_win_set_config(window,{hide=true});vim.cmd('redraw!')
    vim.api.nvim_win_set_config(window,{hide=false});vim.cmd('redraw!')
    vim.api.nvim_win_close(window,true)
   end
  end
  vim.api.nvim_set_current_win(parent)
  for _,line in ipairs({2,20,70,10,120,1}) do
   vim.api.nvim_win_set_cursor(parent,{line,0});vim.cmd('normal! zt');vim.cmd('redraw!')
   report[#report+1]=vim.fn.winsaveview()
  end
  return report
 ]])
 -- Compare the latest viewport event per grid: batching of earlier redraws may differ.
 local viewport={}
 while true do
  local message=n.next_msg(10)
  if not message then break end
  if message[1]=='notification' and message[2]=='redraw' then
   for _,event in ipairs(message[3]) do
    if event[1]=='win_viewport' then
     for i=2,#event do viewport[tostring(event[i][1])]=event[i] end
    end
   end
  end
 end
 assert(next(viewport), 'No win_viewport notification received (multigrid='..tostring(multigrid)..')')
 report[#report+1]=viewport
 n.get_session():close()
end
local file=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'))
file:write(vim.json.encode(report));file:close();os.exit(0)
