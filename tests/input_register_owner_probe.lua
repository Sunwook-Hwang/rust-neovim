-- Selected register diagnostics/evaluation/yank messages through production functions.
jit.off()
local ffi=require('ffi')
ffi.cdef[[
typedef struct{int lnum,col,coladd;} OwnerPosition;
typedef struct{char *data;size_t size;} OwnerString;
typedef struct{OwnerString *y_array;size_t y_size;int y_type,y_width;uint64_t timestamp;void *additional_data;} OwnerRegister;
typedef struct{int op_type,regname,motion_type,motion_force;bool use_reg_one,inclusive,end_adjusted;OwnerPosition start,end,cursor_start;int line_count;bool empty,is_VIsual;int start_vcol,end_vcol,prev_opcount,prev_count0;bool excl_tr_ws;} OwnerOperator;
OwnerRegister *get_yank_register(int,int);void op_yank_reg(OwnerOperator *,bool,OwnerRegister *,bool);
bool get_spec_reg(int,char **,bool *,bool);void xfree(void *);int do_record(int);
]]
local rows={}
local function record(label,fn)local ok,value=pcall(fn);rows[#rows+1]={label,ok,ok and value or tostring(value)}end
local buffer=vim.api.nvim_create_buf(false,true);vim.api.nvim_set_current_buf(buffer)
vim.o.report=0;vim.wo.wrap=false;vim.wo.foldenable=false
for motion=0,2 do for _,count in ipairs({1,2})do for _,name in ipairs({0,97})do
 vim.api.nvim_buf_set_lines(buffer,0,-1,true,{'first','middle','tail'});vim.api.nvim_win_set_cursor(0,{1,0})
 local op=ffi.new('OwnerOperator');op.op_type=1;op.regname=name;op.motion_type=motion;op.inclusive=true;op.start.lnum=1;op['end'].lnum=count;op['end'].col=2;op.line_count=count;op.start_vcol=0;op.end_vcol=2
 _G.register_owner_capture=function()ffi.C.op_yank_reg(op,true,ffi.C.get_yank_register(name,1),false)end
 local text=vim.fn.execute('lua register_owner_capture()')
 rows[#rows+1]={'yank',motion,count,name,text,vim.fn.getreg(name==0 and '"'or string.char(name),1,true)}
end end end
_G.register_owner_capture=nil
for _,expr in ipairs({'"한🙂"','1234','"a\\nb"','unknown_owner_variable'})do
 record('expr:'..expr,function()vim.fn.setreg('=',expr);return vim.fn.getreg('=')end)
end
for _,value in ipairs({'99999999','missing_owner_buffer','0'})do record('alternate:'..value,function()return vim.fn.setreg('#',value)end)end
for _,value in ipairs({'owner-search','한🙂'})do record('search:'..value,function()vim.fn.setreg('/',value);return vim.fn.getreg('/')end)end
for _,reg in ipairs({37,35,47,61})do
 _G.register_owner_capture=function()
  local text=ffi.new('char *[1]');local allocated=ffi.new('bool[1]')
  local ok=ffi.C.get_spec_reg(reg,text,allocated,true)
  rows[#rows+1]={'special',reg,ok,text[0]~=nil and ffi.string(text[0])or false,allocated[0]}
  if allocated[0]then ffi.C.xfree(text[0])end
 end
 local ok,text=pcall(vim.fn.execute,'lua register_owner_capture()')
 rows[#rows+1]={'special_message',reg,ok,tostring(text)}
end
_G.register_owner_capture=nil
record('recording',function()local before=ffi.C.do_record(97);local after=ffi.C.do_record(0);return{before,after,vim.fn.reg_recording(),vim.fn.reg_recorded()}end)
io.stdout:write(vim.json.encode(rows))
