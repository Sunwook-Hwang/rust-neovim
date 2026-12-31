-- Direct production function contracts: no attached UI, E2E or timing.
jit.off()
local ffi=require('ffi');ffi.cdef[[
typedef struct{int lnum,col,coladd;} mouse_pos;
extern void *curwin;bool default_grid_alloc(void);int vcol2col(void *,int,int,int *);bool mouse_comp_pos(void *,int *,int *,int *);void *mouse_find_win_inner(int *,int *,int *);void *mouse_find_win_outer(int *,int *,int *);bool is_mouse_key(int);void setmouse(void);void reset_dragwin(void);
int fixture_snapshot(void *,int64_t *);void fixture_bounds(void *,int,int);void fixture_mouse(int,int,int);int fixture_winid(void *);int fixture_get_mouse_class(char *);void fixture_word(mouse_pos *,bool);int fixture_scroll_line_len(int);int fixture_find_longest_lnum(void);bool fixture_do_mousescroll_horiz(int);int fixture_get_fpos_of_mouse(mouse_pos *);void fixture_mouse_check_grid(int *,int *);bool fixture_mouse_model_popup(void);void fixture_set_mouse_topline(void *);void fixture_clear_shape_table(void);const char *fixture_parse(const char *,int);int fixture_shapes(int *);int fixture_mode(int,bool,bool,bool);void fixture_styles(char *);void fixture_grid_cell(void *,int,int,int);
bool cursor_is_block_during_visual(bool);int cursor_mode_str2int(const char *);bool cursor_mode_uses_syn_id(int);
]]
local h=ffi.load(assert(os.getenv('REOVIM_MOUSE_HELPER')));local rows={};local function add(...)rows[#rows+1]={...}end
local function state(w)local a=ffi.new('int64_t[16]');local n=h.fixture_snapshot(w,a);local r={};for i=0,n-1 do r[#r+1]=tonumber(a[i])end;return r end
local function shapes()local a=ffi.new('int[162]');local n=h.fixture_shapes(a);local r={};for i=0,n-1 do r[#r+1]=tonumber(a[i])end;return r end
vim.o.columns=48;vim.o.lines=18;vim.o.showmode=false;vim.o.belloff='all';ffi.C.default_grid_alloc()
for _,value in ipairs({'','n:block','a:ver25-blinkwait300-blinkon200-blinkoff100','n-v:block,i-ci:ver15,r-cr:hor20,o:hor50','v:ver80','v:block,ve:hor20','N-V:VER25-BLINKON300','n:Cursor/lCursor','a:block,n:hor10-Cursor,i:ver30-lCursor','n','n:ver','n:hor0','x:block',':block','n:blinkon','n:blinkwait0','n:ver999999999999999999999','n:block,','ve:ver25','e:block'})do
 local e=h.fixture_parse(value,2);add('parse',value,e~=nil and ffi.string(e)or '',shapes(),ffi.C.cursor_is_block_during_visual(false),ffi.C.cursor_is_block_during_visual(true))
 local out=ffi.new('char[32768]');h.fixture_styles(out);add('styles',value,ffi.string(out))
 for _,id in ipairs({0,1,2,999})do add('syn-id',value,id,ffi.C.cursor_mode_uses_syn_id(id))end
end
h.fixture_clear_shape_table();add('clear',shapes())
for _,mode in ipairs({'normal','visual','insert','replace','cmdline_normal','cmdline_insert','cmdline_replace','operator','visual_select','cmdline_hover','statusline_hover','statusline_drag','vsep_hover','vsep_drag','more','more_lastline','showmatch','terminal'})do add('mode-name',mode,ffi.C.cursor_mode_str2int(mode))end
for _,mode in ipairs({1,0x10,0x110,0x210,0x6010,0x80})do for _,finish in ipairs({false,true})do for _,visual in ipairs({false,true})do for _,exclusive in ipairs({false,true})do add('mode',mode,finish,visual,exclusive,h.fixture_mode(mode,finish,visual,exclusive))end end end end
for key=-32768,255 do add('key',key,ffi.C.is_mouse_key(key))end
for mode=1,12 do
 vim.cmd('only! | enew!');vim.api.nvim_buf_set_lines(0,0,-1,true,{'','short','ab\t界🙂xy','á cafe αβ + == !','𐀀long '..string.rep('界 abc ',18),'same length','tiny','last'})
 vim.wo.wrap=mode%2==0;vim.wo.number=mode%3==0;vim.wo.relativenumber=mode%4==0;vim.wo.foldcolumn=mode%3==0 and '1' or '0';vim.wo.statuscolumn=mode%6==0 and '%l' or '';vim.wo.list=mode%4==0;vim.wo.showbreak=mode%3==0 and '↪' or '';vim.wo.listchars='tab:>-,precedes:<'
 vim.wo.rightleft=mode%5==0;vim.o.selection=mode%2==0 and 'exclusive' or 'inclusive';vim.o.virtualedit=mode%4==0 and 'all' or '';vim.wo.foldmethod='manual';if mode%3==0 then vim.cmd('3,4fold')end
 local w=ffi.C.curwin
 for n=1,8 do
  vim.fn.winrestview({lnum=n,col=0,topline=1,leftcol=0,skipcol=0,topfill=0});h.fixture_bounds(w,1,9)
  add('length',mode,n,h.fixture_scroll_line_len(n),h.fixture_find_longest_lnum())
  for _,v in ipairs({-1,0,1,2,3,4,7,16,47,200})do local a=ffi.new('int[1]',999);add('column',mode,n,v,ffi.C.vcol2col(w,n,v,a),tonumber(a[0]))end
  local line=vim.api.nvim_buf_get_lines(0,n-1,n,true)[1];local chars=ffi.new('char[?]',#line+1,line)
  for col=0,#line do
   -- Selection positions are character starts, including the trailing NUL.
   local byte=line:byte(col+1);if not byte or byte<128 or byte>=192 then
    add('class',mode,n,col,h.fixture_get_mouse_class(chars+col))
    for _,endword in ipairs({false,true})do local p=ffi.new('mouse_pos',{n,col,0});h.fixture_word(p,endword);add('word',mode,n,col,endword,tonumber(p.col))end
   end
  end
 end
 for _,left in ipairs({0,1,4,30,200})do vim.fn.winrestview({lnum=2,col=0,topline=1,leftcol=0,skipcol=0,topfill=0});h.fixture_bounds(w,1,9);add('horizontal',mode,left,h.fixture_do_mousescroll_horiz(left),state(w))end
 for _,r in ipairs({-1,0,1,2,5,8,14,25})do for _,c in ipairs({-1,0,1,4,30,48})do
  vim.fn.winrestview({lnum=2,col=0,topline=1,leftcol=0,skipcol=0,topfill=0});local row,col,n=ffi.new('int[1]',r),ffi.new('int[1]',c),ffi.new('int[1]');add('compose',mode,r,c,ffi.C.mouse_comp_pos(w,row,col,n),tonumber(row[0]),tonumber(col[0]),tonumber(n[0]))
  h.fixture_mouse(1,r,c);local p=ffi.new('mouse_pos');add('position',mode,r,c,h.fixture_get_fpos_of_mouse(p),tonumber(p.lnum),tonumber(p.col),tonumber(p.coladd))
  for _,outer in ipairs({false,true})do local g,rr,cc=ffi.new('int[1]',1),ffi.new('int[1]',r),ffi.new('int[1]',c);local win=(outer and ffi.C.mouse_find_win_outer or ffi.C.mouse_find_win_inner)(g,rr,cc);add('window',mode,r,c,outer,h.fixture_winid(win),tonumber(g[0]),tonumber(rr[0]),tonumber(cc[0]))end
 end end
 vim.o.mousemodel=mode%2==0 and 'popup' or 'extend';add('model',mode,h.fixture_mouse_model_popup());h.fixture_set_mouse_topline(w);ffi.C.reset_dragwin();ffi.C.setmouse()
 h.fixture_mouse(1,0,0);for _,value in ipairs({-3,-2,-1,0,7})do h.fixture_grid_cell(w,0,0,value);local col,flags=ffi.new('int[1]',99),ffi.new('int[1]',1);h.fixture_mouse_check_grid(col,flags);add('cell',mode,value,tonumber(col[0]),tonumber(flags[0]))end
end
-- Tree routing and floating grids use actual production window objects.
vim.cmd('only! | vsplit | split');for _,grid in ipairs({1,99999})do for r=-1,19 do for c=-1,50,5 do local g,rr,cc=ffi.new('int[1]',grid),ffi.new('int[1]',r),ffi.new('int[1]',c);local w=ffi.C.mouse_find_win_inner(g,rr,cc);add('split',grid,r,c,h.fixture_winid(w),tonumber(g[0]),tonumber(rr[0]),tonumber(cc[0]))end end end
io.stdout:write(vim.json.encode(rows))
