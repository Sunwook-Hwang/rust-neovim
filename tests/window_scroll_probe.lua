-- Production movement/scroll contracts, without attached UI or timing.
jit.off()
local ffi=require('ffi')
ffi.cdef[[
typedef struct{int lnum,col,coladd;} scroll_pos;
typedef struct{int lnum,fill,height;} scroll_lineoff;
extern void *curwin,*curbuf,*curtab;
int fixture_snapshot(void *,int64_t *);void fixture_seed(void *,int,int);
void fixture_topline_back(void *,scroll_lineoff *);void fixture_topline_back_winheight(void *,scroll_lineoff *,int);void fixture_botline_forw(void *,scroll_lineoff *);bool fixture_check_top_offset(void *);void fixture_cursor_correct_sms(void *);int fixture_get_scroll_overlap(int);bool fixture_scroll_with_sms(int,int,int *);int fixture_virtcol2col(void *,int,int);
bool default_grid_alloc(void);void update_topline(void *);void curs_columns(void *,int);void cursor_correct(void *);void do_check_cursorbind(void);void scroll_redraw(int,int);bool scrolldown(void *,int,int);bool scrollup(void *,int,bool);void scrolldown_clamp(void);void scrollup_clamp(void);void scroll_cursor_top(void *,int,int);void scroll_cursor_bot(void *,int,bool);void scroll_cursor_halfway(void *,bool,bool);int pagescroll(int,int,bool);void textpos2screenpos(void *,scroll_pos *,int *,int *,int *,int *,bool);
]]
local helper=ffi.load(assert(os.getenv('REOVIM_VIEWPORT_HELPER')))
local rows={}
local function add(label,...)rows[#rows+1]={label,...}end
local function state(w)local out=ffi.new('int64_t[32]');local n=helper.fixture_snapshot(w,out);local r={};for i=0,n-1 do r[#r+1]=tonumber(out[i])end;return r end
vim.o.columns=36;vim.o.lines=16;vim.o.showmode=false;vim.o.belloff='all'
-- Allocate the real grid through its owner to exercise the valid-screen branch.
ffi.C.default_grid_alloc()
local ns=vim.api.nvim_create_namespace('scroll-contract')
for mode=1,16 do
 local b=vim.api.nvim_create_buf(false,true);vim.api.nvim_set_current_buf(b);local lines={}
 for n=1,80 do lines[n]=(n%4==0 and 'short' or ('row '..n..' 界🙂\t'..string.rep('wrapped ',10)))end
 vim.api.nvim_buf_set_lines(b,0,-1,true,lines)
 vim.wo.wrap=mode%2==0;vim.wo.smoothscroll=mode%4==0;vim.wo.number=mode%3==0;vim.wo.relativenumber=mode%4==0;vim.wo.foldcolumn=mode%3==0 and '2' or '0';vim.wo.signcolumn=mode%4==0 and 'yes:2' or 'auto';vim.wo.statuscolumn=mode%7==0 and '%l' or '';vim.wo.showbreak=mode%4==0 and '↪' or '';vim.wo.list=mode%5==0;vim.wo.listchars='tab:>-,precedes:<'
 vim.o.scrolloff=mode%4;vim.o.sidescrolloff=mode%3;vim.o.sidescroll=mode%2==0 and 1 or 0;vim.o.cpoptions=mode%2==0 and 'n' or '';vim.o.scrolljump=mode%2==0 and -25 or 2
 vim.wo.foldmethod='manual';if mode%3==0 then vim.cmd('12,17fold | 25,29fold')end
 if mode%4==0 then vim.api.nvim_buf_set_extmark(b,ns,19,0,{virt_lines={{{'filler','Normal'}},{{'filler2','Normal'}}},virt_lines_above=true})end
 local w=ffi.C.curwin;local prefix=tostring(mode)
 local function reset(line,col)
  vim.fn.winrestview({lnum=line,col=col,topline=20,leftcol=0,skipcol=0,topfill=0});helper.fixture_seed(w,0,0);helper.fixture_seed(w,6,0)
 end
 for _,line in ipairs({1,11,20,21,40,80})do
  reset(line,12);ffi.C.update_topline(w);add(prefix..':top',line,state(w));ffi.C.curs_columns(w,1);add(prefix..':columns',line,state(w))
  for _,localpos in ipairs({false,true})do
   local p=ffi.new('scroll_pos',{line,12,0});local a,c,d,e=ffi.new('int[1]'),ffi.new('int[1]'),ffi.new('int[1]'),ffi.new('int[1]');ffi.C.textpos2screenpos(w,p,a,c,d,e,localpos);add(prefix..':screen',line,localpos,tonumber(a[0]),tonumber(c[0]),tonumber(d[0]),tonumber(e[0]))
  end
  for _,col in ipairs({1,4,20,400})do add(prefix..':virtual-column',line,col,helper.fixture_virtcol2col(w,line,col))end
 end
 for _,direction in ipairs({-1,1})do
  for _,count in ipairs({1,3,8})do
   reset(24,15);local moved;if direction==1 then moved=ffi.C.scrollup(w,count,true)else moved=ffi.C.scrolldown(w,count,1)end;add(prefix..':scroll',direction,count,moved,state(w))
   reset(24,15);ffi.C.scroll_redraw(direction==1 and 1 or 0,count);add(prefix..':scroll-redraw',direction,count,state(w))
   reset(24,15);local cursorcount=ffi.new('int[1]',count);add(prefix..':smooth',direction,count,helper.fixture_scroll_with_sms(direction,count,cursorcount),tonumber(cursorcount[0]),state(w))
   for _,half in ipairs({false,true})do reset(24,15);add(prefix..':page',direction,count,half,ffi.C.pagescroll(direction,count,half),state(w))end
  end
  reset(24,15);add(prefix..':overlap',direction,helper.fixture_get_scroll_overlap(direction),state(w))
 end
 for _,atend in ipairs({false,true})do for _,prefer in ipairs({false,true})do reset(30,10);ffi.C.scroll_cursor_halfway(w,atend,prefer);add(prefix..':halfway',atend,prefer,state(w))end end
 for _,minimum in ipairs({0,2,8})do
  reset(11,10);ffi.C.scroll_cursor_top(w,minimum,1);add(prefix..':cursor-top',minimum,state(w))
  for _,set in ipairs({false,true})do reset(30,10);ffi.C.scroll_cursor_bot(w,minimum,set);add(prefix..':cursor-bot',minimum,set,state(w))end
 end
 for _,line in ipairs({1,20,30,80})do
  reset(line,10);ffi.C.cursor_correct(w);add(prefix..':correct',line,state(w));helper.fixture_cursor_correct_sms(w);add(prefix..':correct-sms',line,state(w))
  reset(line,10);ffi.C.scrolldown_clamp();add(prefix..':down-clamp',line,state(w));ffi.C.scrollup_clamp();add(prefix..':up-clamp',line,state(w))
  for _,op in ipairs({'topline_back','topline_back_winheight','botline_forw'})do
   local offset=ffi.new('scroll_lineoff',{line,0,0});if op=='topline_back_winheight'then helper['fixture_'..op](w,offset,0)else helper['fixture_'..op](w,offset)end
   add(prefix..':line-step',line,op,tonumber(offset.lnum),tonumber(offset.fill),tonumber(offset.height))
  end
  add(prefix..':top-offset',line,helper.fixture_check_top_offset(w))
 end
 vim.api.nvim_buf_delete(b,{force=true})
end
for _,expr in ipairs({'screenpos(0,1,1)','screenpos(0,999,1)','screenpos(9999,1,1)','screenpos(0,0,0)','screenpos(0,1,999)','virtcol2col(0,1,1)','virtcol2col(0,1,99)','virtcol2col(0,-1,1)','virtcol2col(0,999,1)','virtcol2col(0,1,-1)','virtcol2col([],1,1)','virtcol2col(0,[],1)','virtcol2col(0,1,[])'})do local ok,value=pcall(vim.fn.eval,expr);add('builtin',expr,ok,value)end
vim.cmd('only! | enew!');vim.api.nvim_buf_set_lines(0,0,-1,true,{'a','界🙂','third','fourth'});vim.cmd('vsplit');local first=vim.api.nvim_get_current_win();vim.wo.cursorbind=true;vim.cmd('wincmd w');vim.wo.cursorbind=true;vim.api.nvim_win_set_cursor(0,{3,2});ffi.C.do_check_cursorbind();add('cursorbind',vim.api.nvim_win_get_cursor(first),vim.api.nvim_win_get_cursor(0));ffi.C.do_check_cursorbind();add('cursorbind-repeat',vim.api.nvim_win_get_cursor(first),vim.api.nvim_win_get_cursor(0))
io.stdout:write(vim.json.encode(rows))
