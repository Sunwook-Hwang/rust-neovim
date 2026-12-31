local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_qf_parser_fixture(int,int,int,const char*,const char*);void api_free_array(AutoCmdArray);]]
ffi.cdef[[typedef struct{AutoCmdString key;AutoCmdObj value;}AutoCmdPair;typedef struct{size_t size,capacity;AutoCmdPair*items;}AutoCmdDictionary;]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'))
local function object(o)
 if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size):gsub(".",function(x)return string.format("%02x",x:byte())end)elseif o.type==6 then local d={};local ptr=ffi.cast('AutoCmdDictionary*',o.data.dict);for i=0,tonumber(ptr.size)-1 do local item=ptr.items[i];d[ffi.string(item.key.data,item.key.size)]=object(item.value)end;return d elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,op,variant,title,line)
 local a=lib.reovim_qf_parser_fixture(rust,op,variant,title,line);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)



local rows={}
local patterns={'','%f:%l:%m','%f:%l:%c:%m','%f:%f','%D%l','%r','%q','%*x','%*[abc','%*[^a-z]%m','%*\\d:%m','%+G%.%#','%A%f:%l:%m','%C%p^','%Z%t','%P%f','%f\\,%l\\,%m','%f:%l:%','%f:%s:%m','%o:%f:%l:%m'}
for _,pattern in ipairs(patterns)do for op=0,1 do local c=run(0,op,0,pattern,'');local r=run(1,op,0,pattern,'');assert(vim.deep_equal(c,r),vim.inspect({op,pattern,c,r}));rows[#rows+1]={op,pattern,c}end end
local values={'','1','-7','2147483647','2147483648','999999999999999999999999999','2','text','  	 .-','目录',string.rep('x',4096)}
for code=0,13 do for flags=0,3 do for _,value in ipairs(values)do local variant=code*4+flags;local c=run(0,2,variant,'',value);local r=run(1,2,variant,'',value);assert(vim.deep_equal(c,r),vim.inspect({code,flags,value,c,r}));rows[#rows+1]={2,variant,value,c}end end end
for _,value in ipairs(values)do for op=3,4 do local c=run(0,op,0,'',value);local r=run(1,op,0,'',value);assert(vim.deep_equal(c,r),vim.inspect({op,value,c,r}));rows[#rows+1]={op,value,c}end end
for _,pattern in ipairs(patterns)do for flags=0,3 do for _,value in ipairs({'demo.c:2:message','E','  	 ^','text','1:2:message'})do local c=run(0,5,flags,pattern,value);local r=run(1,5,flags,pattern,value);assert(vim.deep_equal(c,r),vim.inspect({pattern,flags,value,c,r}));rows[#rows+1]={5,pattern,flags,value,c}end end end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
