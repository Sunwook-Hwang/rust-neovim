local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_regex_finish_fixture(int,int,int,int,const char*);int reovim_regex_finish_native_layout(void);void api_free_array(AutoCmdArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_regex_finish_native_layout()==1)
local function object(o)
 if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size)elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,op,variant,character,input)
 local a=lib.reovim_regex_finish_fixture(rust,op,variant,character,input);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)
local rows={}
local function compare(op,variant,character,input)
 local c=run(0,op,variant,character,input);local r=run(1,op,variant,character,input)
 assert(vim.deep_equal(c,r),vim.inspect({op,variant,character,input,c,r}));rows[#rows+1]={op,variant,character,input,c}
end
for character=0,255 do compare(0,0,character,'')end
for variant=0,9 do for _,character in ipairs({0,9,65,255,945})do compare(1,variant,character,'α-pattern')end end
for variant=0,9 do for _,character in ipairs({-1024,-957,-856,0,97,945})do compare(2,variant,character,'α-pattern')end end
for variant=0,9 do for _,input in ipairs({'','abc','a*','a\\+','a|b','\\(a\\)','\\(','[abc]','[','a\\zs','a\\{2,3}','a\\@!','αβ','(ab)','[[:alpha:]]'})do compare(3,variant,0,input)end end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
