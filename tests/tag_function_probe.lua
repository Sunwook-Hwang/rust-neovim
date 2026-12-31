local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_tag_function_fixture(int,int,int,const char*,const char*);int reovim_tag_function_native_layout(void);void api_free_array(AutoCmdArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_tag_function_native_layout()==1)
local function object(o)
 if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size):gsub(".",function(x)return string.format("%02x",x:byte())end)elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,op,variant,input,right,count)
 local a=lib.reovim_tag_function_fixture(rust,op,variant,input,right);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)

local root=assert(os.getenv('REOVIM_TAG_FIXTURE'))
vim.cmd('edit '..vim.fn.fnameescape(root..'/nested/deep/buf.c'))
vim.api.nvim_buf_set_lines(0,0,-1,false,{'alpha','beta'})
local returned,captured
_G.TagFunctionContract=function(p,f,i)
 captured={p,f,vim.deepcopy(i)}
 vim.api.nvim_win_set_cursor(0,{2,0})
 return returned
end
local rows={}
local cases={vim.NIL,{},'invalid',1,{1},{vim.NIL},{{name='a',filename='a.c',cmd='1'}},{{name='',filename='',cmd=''}},{{name='a',filename='a.c',cmd='1',kind='f'}},{{name='a',filename='a.c',cmd='1',kind='',user_data='payload',other='extra',ignored=9}},{{name='a',filename='a.c',cmd='1'},{name='broken'}},{{name='a',filename='a.c',cmd='1'},99},{{name='目录',filename='目录.c',cmd='/目录/',kind='α',user_data='值'}},{{name='a',filename=3,cmd='1'}},{{name=vim.NIL,filename='a.c',cmd='1'}},{{name='a',filename='a.c',cmd='1',kind=vim.NIL}},{{name='a\2b',filename='a.c',cmd='1',user_data='v\2w'}}}
local many={};for i=1,140 do many[#many+1]={name='tag'..i,filename='file'..i,cmd=tostring(i),kind='f',user_data=string.rep('x',64)}end;cases[#cases+1]=many
for _,stack in ipairs({false,true})do
 vim.fn.settagstack(0,{items=stack and {{tagname='stack',from={vim.fn.bufnr(),1,1,0},user_data='stack payload'}}or {}},'r')
 for _,enabled in ipairs({false,true})do
  vim.o.tagfunc=enabled and 'v:lua.TagFunctionContract' or ''
  for op=0,3 do for _,flags in ipairs({0,2,4,6,64,66,68,70})do for index,result in ipairs(cases)do
   returned=result;captured=nil;vim.api.nvim_win_set_cursor(0,{1,0});local c=run(0,op,flags,'query',root..'/a.c');local ca=captured
   captured=nil;vim.api.nvim_win_set_cursor(0,{1,0});local r=run(1,op,flags,'query',root..'/a.c');local ra=captured
   assert(vim.deep_equal(c,r)and vim.deep_equal(ca,ra),vim.inspect({stack,enabled,op,flags,index,c,r,ca,ra}));rows[#rows+1]={stack,enabled,op,flags,index,c,ca or {}}
  end end end
 end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
