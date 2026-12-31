local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_regex_boundary_fixture(int,int,const char*,int,int);int reovim_regex_boundary_native_layout(void);void api_free_array(AutoCmdArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_regex_boundary_native_layout()==1)
local function object(o)
 if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size)elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,op,input,variant,character)
 local a=lib.reovim_regex_boundary_fixture(rust,op,input,variant,character);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)
vim.api.nvim_buf_set_lines(0,0,-1,false,{'alpha','目录','third','fourth','fifth'})
local rows={}
for op=0,17 do for variant=0,7 do for _,input in ipairs({'','l','cl','abc','\\/alpha/','[a/]','目录'})do
 local character=({0,47,65,97,0x3b1,0x391,0x4e00,0x1f642})[variant+1]
 local c=run(0,op,input,variant,character);local r=run(1,op,input,variant,character);assert(vim.deep_equal(c,r),vim.inspect({op,variant,input,c,r}));rows[#rows+1]={op,variant,input,c}
end end end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
