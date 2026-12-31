local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_tag_parser_fixture(int,int,int,const char*,const char*,size_t);int reovim_tag_native_layout(void);void api_free_array(AutoCmdArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_tag_native_layout()==1)
local function object(o)
 if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size)elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,op,variant,input,right,count)
 local a=lib.reovim_tag_parser_fixture(rust,op,variant,input,right,count);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)
local rows={}
local function compare(op,variant,input,right,count)
 local c=run(0,op,variant,input,right,count);local r=run(1,op,variant,input,right,count)
 assert(vim.deep_equal(c,r),vim.inspect({op,variant,input,right,count,c,r}));rows[#rows+1]={op,variant,input:gsub(".",function(v)return string.format("%02x",v:byte())end),right:gsub(".",function(v)return string.format("%02x",v:byte())end),count,c}
end
local lines={'','name','name\tfile','name\tfile\t','name\tfile\t12;"','名\t目录/file\t/^α$/;"\tkind:f\tline:7\tuser_data:值','name\tfile\t12;"\tuser_data:x\tkind:c\tline:99','name\tfile\t12;"\tfunction\tfile:','name\tfile\t/^x\\/$/;"\tkind:v','name\tfile\t1;2;"\tkind:f','name\tfile\tfoo|;"\tkind:f','name\tfile\t12;"\tline:-3\tkind:α\tuser_data:目录\r\n','name\tfile\t12;"\tunknown:value\tkind:f','name\tfile\t12;"\tfile:yes'}
for op=0,3 do for variant=0,7 do for _,input in ipairs(lines)do compare(op,variant,input,'',0)end end end
for variant=0,7 do for _,left in ipairs({'','abc','z','[','α','a\255'})do for _,right in ipairs({'','ABC','Z','[','β','a\254'})do for _,count in ipairs({0,1,2,4,64})do compare(4,variant,left,right,count)end end end end
for variant=0,7 do for _,input in ipairs({'','abc','^abc','^a.*','\\<word','\\<word$','^αβ','[','^a\\+','^目录','^a~b','^a[b','^a$b'})do compare(5,variant,input,'',0)end end
for variant=0,7 do for _,input in ipairs(lines)do compare(6,variant,input,'',0)end end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
