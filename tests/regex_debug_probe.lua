local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_regex_debug_fixture(int,int,int,int);int reovim_regex_debug_native_layout(void);void api_free_array(AutoCmdArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_regex_debug_native_layout()==1)
local function object(o)
 if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size)elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,op,variant,character)
 local a=lib.reovim_regex_debug_fixture(rust,op,variant,character);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)
local rows={}
local function compare(op,variant,character)
 local c=run(0,op,variant,character);local r=run(1,op,variant,character)
 assert(vim.deep_equal(c,r),vim.inspect({op,variant,character,c,r}));rows[#rows+1]={op,variant,character,c}
end
for op=0,9 do for variant=0,7 do for _,character in ipairs({-1024,-1023,-1008,-886,-856,0,97,945})do compare(op,variant,character)end end end
-- Include every opcode, newline variant, unknown value and one-byte truncation value.
for character=-1100,-700 do compare(0,0,character)end
for character=0,512 do compare(0,0,character)end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
