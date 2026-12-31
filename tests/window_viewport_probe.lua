-- Direct window/viewport function contracts with Native state observations.
jit.off()
local ffi=require('ffi')
ffi.cdef[[
extern void *curwin,*curbuf,*curtab;
int fixture_all_windows(int *);int fixture_snapshot(void *,int64_t *);void fixture_seed(void *,int,int);void fixture_log(void);int fixture_compare_int(int,int);
int fixture_adjust_plines_for_skipcol(void *);void fixture_comp_botline(void *);void fixture_curs_rows(void *);void fixture_redraw_for_cursorcolumn(void *);void fixture_redraw_for_cursorline(void *);void fixture_reset_skipcol(void *);int fixture_scrolljump_value(void *);int fixture_skipcol_from_plines(void *,int);
int win_col_off(void *);int win_col_off2(void *);void set_valid_virtcol(void *,int);void update_curswant(void);void update_curswant_force(void);void check_cursor_moved(void *);void changed_window_setting(void *);void changed_window_setting_all(void);void changed_cline_bef_curs(void *);void changed_line_abv_curs(void);void changed_line_abv_curs_win(void *);void invalidate_botline_win(void *);void approximate_botline_win(void *);void check_topfill(void *,bool);void set_topline(void *,int);void adjust_skipcol(void);void validate_cursor_col(void *);void validate_virtcol(void *);void validate_cheight(void *);void validate_cursor(void *);void validate_botline_win(void *);void set_empty_rows(void *,int);int plines_correct_topline(void *,int,int *,bool,bool *);int sms_marker_overlap(void *,int);int cursor_valid(void *);
void check_lnums(bool);void check_lnums_nested(bool);void curwin_init(void);bool frames_locked(void);int get_last_winid(void);bool last_window(void *);int min_rows(void *);bool only_one_window(void);void *prevwin_curwin(void);int64_t win_default_scroll(void *);void win_enter(void *,bool);int win_locked(void *);void win_setheight(int);void win_setwidth(int);bool win_valid(void *);void window_layout_lock(void);void window_layout_unlock(void);
]]
local helper=ffi.load(assert(os.getenv('REOVIM_VIEWPORT_HELPER')))
local rows={}
local function state(w)
 local out=ffi.new('int64_t[32]');local n=helper.fixture_snapshot(w,out);local result={}
 for i=0,n-1 do result[#result+1]=tonumber(out[i]) end
 return result
end
local function add(label,...)rows[#rows+1]={label,...}end
vim.o.columns=36;vim.o.lines=16;vim.o.showmode=false;vim.o.belloff='all'
local ns=vim.api.nvim_create_namespace('viewport-contract')
for mode=1,16 do
 local b=vim.api.nvim_create_buf(false,true);vim.api.nvim_set_current_buf(b)
 local lines={};for n=1,24 do lines[n]=n%3==0 and 'short' or ('row '..n..' 界🙂\t'..string.rep('wrapped ',12))end
 vim.api.nvim_buf_set_lines(b,0,-1,true,lines)
 vim.wo.wrap=mode%2==0;vim.wo.smoothscroll=mode%2==0;vim.wo.number=mode%3==0;vim.wo.relativenumber=mode%4==0
 vim.wo.list=mode%5==0;vim.wo.listchars='tab:>-,precedes:<';vim.wo.showbreak=mode%4==0 and '↪' or ''
 vim.wo.foldcolumn=mode%3==0 and '2' or '0';vim.wo.signcolumn=mode%4==0 and 'yes:2' or 'auto';vim.wo.statuscolumn=mode%7==0 and '%l' or ''
 vim.wo.cursorcolumn=mode%3==0;vim.wo.cursorline=mode%4==0;vim.wo.cursorlineopt=mode%2==0 and 'screenline' or 'line'
 vim.o.cpoptions=mode%2==0 and 'n' or '';vim.o.scrolloff=mode%3;vim.o.scrolljump=mode%2==0 and -25 or 2
 vim.wo.foldmethod='manual';if mode%3==0 then vim.cmd('3,6fold')end
 if mode%4==0 then vim.api.nvim_buf_set_extmark(b,ns,0,0,{virt_lines={{{'filler','Normal'}},{{'filler2','Normal'}}},virt_lines_above=true})end
 local w=ffi.C.curwin;local prefix=tostring(mode)
 add(prefix..':columns',ffi.C.win_col_off(w),ffi.C.win_col_off2(w))
 for _,col in ipairs({0,10,70})do
  vim.api.nvim_win_set_cursor(0,{1,col});helper.fixture_seed(w,0,0);helper.fixture_seed(w,1,mode%2==0 and 30 or 0)
  ffi.C.validate_virtcol(w);add(prefix..':vcol',col,state(w));ffi.C.validate_cursor_col(w);add(prefix..':cursor-col',col,state(w))
  ffi.C.validate_cheight(w);ffi.C.adjust_skipcol();add(prefix..':skip',col,state(w))
  helper.fixture_reset_skipcol(w);add(prefix..':reset-skip',col,state(w))
 end
 for _,mask in ipairs({0,255})do
  for _,action in ipairs({'check_cursor_moved','changed_window_setting','changed_cline_bef_curs','changed_line_abv_curs_win','invalidate_botline_win','approximate_botline_win','validate_cursor','validate_botline_win'})do
   vim.api.nvim_win_set_cursor(0,{8,4});helper.fixture_seed(w,0,mask);helper.fixture_seed(w,6,0)
   ffi.C[action](w);add(prefix..':'..action,mask,state(w))
  end
  for _,change in ipairs({{3,1},{4,20},{1,30},{8,2}})do
   helper.fixture_seed(w,0,mask);helper.fixture_seed(w,change[1],change[2]);ffi.C.check_cursor_moved(w);add(prefix..':moved',mask,change,state(w));helper.fixture_seed(w,1,0);helper.fixture_seed(w,8,0)
  end
 end
 for _,action in ipairs({'changed_line_abv_curs','changed_window_setting_all','update_curswant','update_curswant_force'})do
  helper.fixture_seed(w,0,0);helper.fixture_seed(w,5,1);ffi.C[action]();add(prefix..':'..action,state(w))
 end
 helper.fixture_seed(w,0,0);ffi.C.set_valid_virtcol(w,14);add(prefix..':set-vcol',state(w))
 for _,line in ipairs({1,3,8})do
  ffi.C.set_topline(w,line);add(prefix..':topline',line,state(w));helper.fixture_seed(w,2,12);ffi.C.check_topfill(w,true);add(prefix..':topfill-down',state(w));helper.fixture_seed(w,2,12);ffi.C.check_topfill(w,false);add(prefix..':topfill-up',state(w));helper.fixture_seed(w,2,0)
  for _,limit in ipairs({false,true})do local next=ffi.new('int[1]',line);local folded=ffi.new('bool[1]');add(prefix..':height',line,limit,ffi.C.plines_correct_topline(w,line,next,limit,folded),tonumber(next[0]),folded[0])end
 end
 ffi.C.set_topline(w,1)
 for _,cached in ipairs({false,true})do
  vim.api.nvim_win_set_cursor(0,{8,4});helper.fixture_seed(w,0,0);helper.fixture_seed(w,cached and 7 or 6,0);helper.fixture_curs_rows(w);add(prefix..':rows',cached,state(w));helper.fixture_comp_botline(w);add(prefix..':botline',cached,state(w));helper.fixture_seed(w,6,0)
 end
 for _,used in ipairs({0,1,5,16})do ffi.C.set_empty_rows(w,used);add(prefix..':empty-rows',used,state(w))end
 helper.fixture_seed(w,0,0);helper.fixture_redraw_for_cursorcolumn(w);helper.fixture_redraw_for_cursorline(w);add(prefix..':redraw',state(w))
 for _,skip in ipairs({0,10,30,70})do helper.fixture_seed(w,1,skip);add(prefix..':skip-height',skip,helper.fixture_adjust_plines_for_skipcol(w))end
 helper.fixture_seed(w,1,0)
 for _,offset in ipairs({0,1,2,6})do add(prefix..':skip-cols',offset,helper.fixture_skipcol_from_plines(w,offset))end
 for _,extra in ipairs({-1,0,2,6})do add(prefix..':marker',extra,ffi.C.sms_marker_overlap(w,extra))end
 add(prefix..':scrolljump',helper.fixture_scrolljump_value(w));add(prefix..':cursor-valid',ffi.C.cursor_valid(w),state(w))
 vim.api.nvim_buf_delete(b,{force=true})
end
for _,a in ipairs({-2147483648,-1,0,1,2147483647})do for _,b in ipairs({-2147483648,-1,0,1,2147483647})do add('int-cmp',a,b,helper.fixture_compare_int(a,b))end end
vim.cmd('only! | enew!')
local w=ffi.C.curwin
add('single',ffi.C.last_window(w),ffi.C.only_one_window(),ffi.C.win_valid(w),ffi.C.win_locked(w),tonumber(ffi.C.win_default_scroll(w)),ffi.C.min_rows(ffi.C.curtab),ffi.C.get_last_winid(),ffi.C.prevwin_curwin()==w,ffi.C.frames_locked())
ffi.C.window_layout_lock();add('layout-lock',ffi.C.frames_locked());ffi.C.window_layout_unlock()
ffi.C.curwin_init();add('init',state(w));ffi.C.check_lnums(true);ffi.C.check_lnums_nested(true)
vim.cmd('vsplit | split');w=ffi.C.curwin
ffi.C.changed_window_setting_all();local all=ffi.new('int[256]');local count=helper.fixture_all_windows(all);local values={};for i=0,count-1 do values[#values+1]=tonumber(all[i])end;add('changed-all-multi',values)
add('multiple',ffi.C.last_window(w),ffi.C.only_one_window(),ffi.C.min_rows(ffi.C.curtab))
for _,size in ipairs({1,5,12})do ffi.C.win_setheight(size);ffi.C.win_setwidth(size+4);add('resize',size,state(w),vim.fn.winlayout())end
ffi.C.win_enter(w,true);helper.fixture_log();add('entry',ffi.C.prevwin_curwin()==w)
vim.cmd('tabnew');add('tabs',ffi.C.last_window(ffi.C.curwin),ffi.C.only_one_window())
io.stdout:write(vim.json.encode(rows))
