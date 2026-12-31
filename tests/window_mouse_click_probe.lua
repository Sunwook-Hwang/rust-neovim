-- Function-level click and callback contracts; no UI input/E2E or timing.
jit.off();local ffi=require('ffi');ffi.cdef[[
extern void *curwin;extern bool VIsual_active;extern int VIsual_mode,mod_mask;bool default_grid_alloc(void);void end_visual_mode(void);void reset_dragwin(void);int vpeekc(void);int safe_vgetc(void);
void fixture_prepare(void);void fixture_mouse(int,int,int);int fixture_snapshot(void *,int64_t *);int fixture_key(int);int fixture_click_entry(int,int,int,int,int,int,int,int,int *);void fixture_callback(const char *,int,int,int);void fixture_tab_definition(int,int,const char *);void fixture_clear_tab_definition(void);void fixture_window_definition(void *,int,const char *);
]]
local h=ffi.load(assert(os.getenv('REOVIM_MOUSE_HELPER')));local records={};local function add(...)records[#records+1]={...}end
local function state()local a=ffi.new('int64_t[16]');local n=h.fixture_snapshot(ffi.C.curwin,a);local r={};for i=0,n-1 do r[#r+1]=tonumber(a[i])end;return r end
local function queued()local r={};for i=1,32 do if ffi.C.vpeekc()==0 then break end;r[#r+1]=ffi.C.safe_vgetc()end;return r end
vim.o.columns=48;vim.o.lines=18;vim.o.mouse='a';vim.o.belloff='all';vim.o.showmode=false;vim.o.clipboard='';ffi.C.default_grid_alloc()
vim.cmd([[function! MouseContract(id, clicks, button, mods)
let g:mouse_contract = [a:id,a:clicks,a:button,a:mods]
return {'returned':[a:id,a:clicks]}
endfunction]])
_G.mouse_lua_contract=function(...)vim.g.mouse_contract={...};return {nested={true,'returned'}}end
for _,name in ipairs({'MouseContract','v:lua.mouse_lua_contract'})do for _,col in ipairs({0,1,2})do for _,button in ipairs({0,1,2,0x300,0x400,99})do for _,mods in ipairs({0,2,4,8,16,0x20,0x40,0x60})do
 -- Direct callback arguments and recursive return ownership.
 ffi.C.mod_mask=mods;h.fixture_callback(name,17,col,button);add('callback',name,col,button,mods,vim.g.mouse_contract);ffi.C.mod_mask=0
end end end end
for mode=1,12 do
 vim.cmd('silent! only! | enew!');vim.api.nvim_buf_set_lines(0,0,-1,true,{'alpha beta gamma','ab\t界🙂xy','(aa [bb]) {cc}','  words + == !','fourth','last'})
 vim.wo.wrap=mode%2==0;vim.wo.number=mode%3==0;vim.wo.statuscolumn='';vim.wo.rightleft=mode%5==0;vim.wo.foldcolumn='0';vim.o.selection=mode%2==0 and 'exclusive' or 'inclusive';vim.o.virtualedit=mode%4==0 and 'all' or '';vim.o.mousemodel=mode%3==0 and 'popup_setpos' or mode%3==1 and 'extend' or 'popup';vim.o.selectmode=mode%4==0 and 'mouse' or '';h.fixture_clear_tab_definition();h.fixture_prepare()
 for _,keyindex in ipairs({0,3,6,9,10,13,16})do for _,mods in ipairs({0,2,4,8,16,0x20,0x40,0x60,0x28})do
  ffi.C.end_visual_mode();ffi.C.reset_dragwin();queued();vim.api.nvim_buf_set_lines(0,0,-1,true,{'alpha beta gamma','ab\t界🙂xy','(aa [bb]) {cc}','  words + == !','fourth','last'});vim.fn.setreg('"','paste');vim.fn.winrestview({lnum=1,col=0,topline=1,leftcol=0});h.fixture_prepare();h.fixture_mouse(1,1,8)
  local out=ffi.new('int[9]');local moved=h.fixture_click_entry(0,h.fixture_key(keyindex),mods,1,0,0,1,mode%2,out);local fields={};for i=0,8 do fields[#fields+1]=tonumber(out[i])end
  add('click',mode,keyindex,mods,moved,fields,state(),vim.fn.mode(),vim.fn.getpos('v'),vim.api.nvim_buf_get_lines(0,0,-1,true),queued())
  if keyindex==0 or keyindex==3 then
   for _,phase in ipairs({keyindex+1,keyindex+2})do h.fixture_mouse(1,2,12);local result=h.fixture_click_entry(0,h.fixture_key(phase),mods,1,0,0,1,0,out);add('drag-release',mode,keyindex,phase,mods,result,state(),vim.fn.mode(),vim.fn.getpos('v'),queued())end
  end
 end end
 for _,entry in ipairs({0,1,2})do for _,operation in ipairs({0,1})do
  ffi.C.end_visual_mode();queued();vim.fn.winrestview({lnum=1,col=0,topline=1,leftcol=0});h.fixture_prepare();h.fixture_mouse(1,2,5);local out=ffi.new('int[9]');add('entry',mode,entry,operation,h.fixture_click_entry(entry,h.fixture_key(0),0,entry==2 and 0x10 or 1,operation,0,2,0,out),state(),tonumber(out[0]),queued())
 end end
end
-- The user callback changes windows and consumes the click; subsequent drag is ignored.
vim.cmd('silent! only! | enew! | vsplit');vim.o.laststatus=2;vim.o.mousemodel='extend';vim.wo.statuscolumn='';vim.wo.number=false;ffi.C.end_visual_mode();h.fixture_prepare()
local clicked=vim.api.nvim_get_current_win();vim.cmd('wincmd w');local other=vim.api.nvim_get_current_win();vim.api.nvim_set_current_win(clicked);h.fixture_prepare()
_G.mouse_change_window=function(...)vim.g.mouse_contract={...};vim.api.nvim_set_current_win(other);return {owned={'callback','result'}}end
h.fixture_window_definition(ffi.C.curwin,3,'v:lua.mouse_change_window');local pos=vim.api.nvim_win_get_position(clicked);h.fixture_mouse(1,pos[1]+vim.api.nvim_win_get_height(clicked),pos[2]+3)
local callback_out=ffi.new('int[9]');add('status-callback',h.fixture_click_entry(0,h.fixture_key(0),0,1,0,0,1,0,callback_out),state(),vim.g.mouse_contract);h.fixture_mouse(1,2,5);add('absorbed-drag',h.fixture_click_entry(0,h.fixture_key(1),0,1,0,0,1,0,callback_out),state());h.fixture_clear_tab_definition();queued()
-- Tab routing uses actual production click definitions, including callback cleanup.
vim.cmd('silent! only! | enew! | tabnew');vim.o.showtabline=2;vim.o.mousemodel='extend';h.fixture_prepare()
for _,typ in ipairs({0,1,3})do h.fixture_tab_definition(typ,1,'MouseContract');h.fixture_mouse(1,0,5);local out=ffi.new('int[9]');add('tab-click',typ,h.fixture_click_entry(0,h.fixture_key(0),0,1,0,0,1,0,out),vim.fn.tabpagenr(),vim.g.mouse_contract);add('tab-release',typ,h.fixture_click_entry(0,h.fixture_key(2),0,1,0,0,1,0,out),vim.fn.tabpagenr())end
h.fixture_clear_tab_definition();ffi.C.end_visual_mode();queued();io.stdout:write(vim.json.encode(records))
