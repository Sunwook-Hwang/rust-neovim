-- Direct controller contracts. No attached UI or timing.
jit.off();local ffi=require('ffi');ffi.cdef[[
extern void *curwin,*curbuf;extern int mouse_dragging;extern bool mouse_past_bottom,mouse_past_eol;
int jump_to_mouse(int,bool *,int);bool default_grid_alloc(void);void reset_dragwin(void);void end_visual_mode(void);
void fixture_prepare(void);void fixture_mouse(int,int,int);int fixture_snapshot(void *,int64_t *);void fixture_bounds(void *,int,int);void fixture_scroll(int,int,int,int,int *);void fixture_move_tab(int);void fixture_mouse_tab_close(int);
]]
local h=ffi.load(assert(os.getenv('REOVIM_MOUSE_HELPER')));local records={};local function add(...)records[#records+1]={...}end
local function state()local out=ffi.new('int64_t[16]');local n=h.fixture_snapshot(ffi.C.curwin,out);local r={};for i=0,n-1 do r[#r+1]=tonumber(out[i])end;return r end
vim.o.columns=48;vim.o.lines=18;vim.o.belloff='all';vim.o.showmode=false;ffi.C.default_grid_alloc()
for mode=1,12 do
 vim.cmd('silent! only! | enew!');local lines={};for n=1,64 do lines[n]=n%3==0 and 'short' or 'row '..n..' ab\t界🙂 '..string.rep('wrap ',12)end;vim.api.nvim_buf_set_lines(0,0,-1,true,lines)
 vim.wo.wrap=mode%2==0;vim.wo.smoothscroll=mode%4==0;vim.wo.number=mode%3==0;vim.wo.statuscolumn=mode%6==0 and '%l' or '';vim.wo.rightleft=mode%5==0;vim.wo.foldcolumn=mode%3==0 and '1' or '0';vim.wo.foldmethod='manual';if mode%3==0 then vim.cmd('12,17fold')end
 vim.o.selection=mode%2==0 and 'exclusive' or 'inclusive';vim.o.virtualedit=mode%4==0 and 'all' or '';vim.o.mouse='a';vim.o.mousemodel='extend';vim.o.mousescroll='ver:3,hor:4'
 if mode%2==0 then vim.cmd('vsplit | split')end;h.fixture_prepare()
 for _,point in ipairs({{1,0,0},{1,2,4},{1,6,25},{1,16,47},{1,22,8},{1,-1,4},{1,5,-1},{9999,0,0}})do
  ffi.C.end_visual_mode();ffi.C.reset_dragwin();vim.fn.winrestview({lnum=20,col=3,topline=18,leftcol=0});h.fixture_prepare();h.fixture_mouse(unpack(point));local incl=ffi.new('bool[1]',true)
  for _,flags in ipairs({0x10,4,8,1,0x21})do
   local result=ffi.C.jump_to_mouse(flags,incl,0);add('jump',mode,point,flags,result,incl[0],ffi.C.mouse_past_bottom,ffi.C.mouse_past_eol,state(),vim.fn.mode())
   add('getmousepos',mode,point,flags,vim.fn.getmousepos())
  end
 end
 -- Start a visual drag in a valid cell and continue beyond the viewport.
 ffi.C.end_visual_mode();vim.fn.winrestview({lnum=20,col=3,topline=18,leftcol=0});h.fixture_prepare();h.fixture_mouse(1,2,10);ffi.C.jump_to_mouse(0x10,nil,0)
 for _,row in ipairs({0,4,20,2})do h.fixture_mouse(1,row,14);ffi.C.mouse_dragging=2;add('visual-drag',mode,row,ffi.C.jump_to_mouse(3,nil,0),state(),vim.fn.mode(),vim.fn.getpos('v'))end;ffi.C.mouse_dragging=0;ffi.C.end_visual_mode()
 for _,kind in ipairs({0,1,2})do for _,dir in ipairs({-2,-1,0,1})do for _,mods in ipairs({0,2,4,6})do
  vim.fn.winrestview({lnum=20,col=3,topline=18,leftcol=0});h.fixture_prepare();h.fixture_mouse(1,2,10);local out=ffi.new('int[4]');h.fixture_scroll(kind,dir,mods,kind==2 and 0x10 or 1,out)
  add('scroll',mode,kind,dir,mods,{tonumber(out[0]),tonumber(out[1]),tonumber(out[2]),tonumber(out[3])},state())
 end end end
end
-- WinEnter can invalidate the clicked window; the controller must re-read curwin.
for _,action in ipairs({'switch','close'})do
 vim.cmd('silent! only! | enew! | vsplit');local target=vim.api.nvim_get_current_win();vim.cmd('wincmd w');local old=vim.api.nvim_get_current_win();for _,w in ipairs(vim.api.nvim_list_wins())do vim.api.nvim_set_option_value('statuscolumn','',{win=w});vim.api.nvim_set_option_value('number',false,{win=w});vim.api.nvim_set_option_value('relativenumber',false,{win=w})end;h.fixture_prepare();local point=vim.api.nvim_win_get_position(target)
 local fired=false;local autocmd=vim.api.nvim_create_autocmd('WinEnter',{once=true,callback=function()fired=true;if action=='close'then vim.api.nvim_win_close(target,true)else vim.api.nvim_set_current_win(old)end end})
 h.fixture_mouse(1,point[1]+1,point[2]+4);add('reentry',action,ffi.C.jump_to_mouse(0x10,nil,0),vim.api.nvim_win_is_valid(target),state(),fired);pcall(vim.api.nvim_del_autocmd,autocmd);assert(fired,'WinEnter reentry contract not exercised')
end
vim.cmd('silent! only! | enew!');for i=1,3 do vim.cmd('tabnew')end
for _,n in ipairs({0,1,4,2,-1,9999})do h.fixture_move_tab(n);add('tabmove',n,vim.fn.tabpagenr(),vim.fn.tabpagenr('$'))end
for _,n in ipairs({2,999,9999,1})do h.fixture_mouse_tab_close(n);add('tabclose',n,vim.fn.tabpagenr(),vim.fn.tabpagenr('$'))end
io.stdout:write(vim.json.encode(records))
