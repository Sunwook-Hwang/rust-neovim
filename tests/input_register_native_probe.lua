-- Actual register functions called directly on initialized Native buffers.
local ffi=require('ffi')
ffi.cdef[[
typedef struct{int lnum,col,coladd;} PutPosition;
typedef struct{char *data;size_t size;} PutString;
typedef struct{PutString *y_array;size_t y_size;int y_type,y_width;uint64_t timestamp;void *additional_data;} PutRegister;
typedef struct{int op_type,regname,motion_type,motion_force;bool use_reg_one,inclusive,end_adjusted;PutPosition start,end,cursor_start;int line_count;bool empty,is_VIsual;int start_vcol,end_vcol,prev_opcount,prev_count0;bool excl_tr_ws;} PutOperator;
void do_put(int,PutRegister *,int,int,int);void op_yank_reg(PutOperator *,bool,PutRegister *,bool);
void do_autocmd_textyankpost(PutOperator *,PutRegister *);void format_reg_type(int,int,char *,size_t);
PutRegister *get_yank_register(int,int);void flush_buffers(int);extern int State;
]]
local records={}
local function hex(s)return(s:gsub('.',function(c)return string.format('%02x',c:byte())end))end
for _,motion in ipairs({-1,0,1,2})do
 for _,width in ipairs({-20,-1,0,1,9,99,2147483646})do
  for length=2,15 do
   local out=ffi.new('char[16]');ffi.fill(out,16,0x5a);ffi.C.format_reg_type(motion,width,out,length)
   records[#records+1]={'format',motion,width,length,hex(ffi.string(out,16))}
  end
 end
end
local fixtures={{''},{'abc','def','last'},{'\tfirst','  middle','tail'},{'🙂界éx','\t🙂end','last'}}
local registers={{{'XY'},'v'},{{'a','界'},'v'},{{'one','two'},'V'},{{'X','🙂'},'\0224'}}
local buffer=vim.api.nvim_create_buf(false,true);vim.api.nvim_set_current_buf(buffer)
vim.bo.tabstop=4;vim.bo.vartabstop='';vim.bo.expandtab=false;vim.bo.autoindent=false;vim.bo.cindent=false;vim.bo.smartindent=false;vim.bo.shiftwidth=2
vim.o.report=100000;vim.wo.wrap=false;vim.wo.foldenable=false
for fi,lines in ipairs(fixtures)do
 for ri,reg in ipairs(registers)do
  for _,dir in ipairs({-1,1})do
   for _,count in ipairs({1,3})do
    for _,flags in ipairs({0,1,2,3,4,8,16,18,64,66})do
     for _,ve in ipairs({'','all','onemore'})do
      for _,col in ipairs({0,#lines[1]})do
       vim.api.nvim_buf_set_lines(buffer,0,-1,true,lines);vim.api.nvim_win_set_cursor(0,{1,col});vim.wo.virtualedit=ve
       vim.fn.setreg('a',reg[1],reg[2]);ffi.C.State=1
       ffi.C.do_put(97,nil,dir,count,flags)
       records[#records+1]={'put',fi,ri,dir,count,flags,ve,col,vim.api.nvim_buf_get_lines(buffer,0,-1,true),vim.api.nvim_win_get_cursor(0),vim.fn.getpos("'["),vim.fn.getpos("']"),vim.fn.getreg('a',1,true),vim.fn.getregtype('a')}
      end
     end
    end
   end
  end
 end
end
vim.wo.virtualedit=''
for motion=0,2 do
 for _,inclusive in ipairs({false,true})do
  for _,append in ipairs({false,true})do
   for _,visual in ipairs({false,true})do
    for _,exclude in ipairs({false,true})do
     vim.api.nvim_buf_set_lines(buffer,0,-1,true,{'  first🙂','\tmiddle','tail'})
     vim.api.nvim_win_set_cursor(0,{1,0});vim.fn.setreg('a',{'OLD'},'v')
     local op=ffi.new('PutOperator');op.op_type=1;op.regname=97;op.motion_type=motion;op.inclusive=inclusive;op.is_VIsual=visual;op.excl_tr_ws=exclude
     op.start.lnum=1;op.start.col=0;op['end'].lnum=2;op['end'].col=3;op.line_count=2;op.start_vcol=0;op.end_vcol=4
     local reg=ffi.C.get_yank_register(97,1);ffi.C.op_yank_reg(op,false,reg,append)
     records[#records+1]={'yank',motion,inclusive,append,visual,exclude,vim.fn.getreg('a',1,true),vim.fn.getregtype('a'),vim.fn.getpos("'["),vim.fn.getpos("']")}
    end
   end
  end
 end
end
local events={}
vim.api.nvim_create_autocmd('TextYankPost',{callback=function()events[#events+1]=vim.deepcopy(vim.v.event)end})
for motion=0,2 do
 vim.fn.setreg('a',{'hook','🙂'},motion==0 and 'v' or motion==1 and 'V' or '\0225')
 local op=ffi.new('PutOperator');op.op_type=1;op.regname=97;op.motion_type=motion;op.inclusive=motion~=1;op.is_VIsual=motion==2
 ffi.C.do_autocmd_textyankpost(op,ffi.C.get_yank_register(97,1))
end
records[#records+1]={'events',events}
-- Ex dispatch invokes production ex_display; observe selected output only.
for _,selector in ipairs({'a','ab','a#%/'})do
 vim.fn.setreg('a',{'list🙂','second'},'V');vim.fn.setreg('b',{'BLOCK'},'\0224')
 records[#records+1]={'display',selector,hex(vim.fn.execute('registers '..selector))}
end
ffi.C.flush_buffers(1)
io.write(vim.json.encode(records),'\n')
