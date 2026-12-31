local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_tag_collect_fixture(int,int,int,const char*,const char*);int reovim_tag_collect_native_layout(void);void api_free_array(AutoCmdArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_tag_collect_native_layout()==1)
local function object(o)
 if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size):gsub(".",function(x)return string.format("%02x",x:byte())end)elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,op,variant,input,right,count)
 local a=lib.reovim_tag_collect_fixture(rust,op,variant,input,right);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)
local rows={}
local inputs={'alpha\tfile\t1','alpha\tfile\t/^alpha$/;"\tfile:','alpha\tfile\t/^alpha$/;"\tkind:f','alpha\tfile\t/^a\r\n','beta\tfile\t/^xx$/','名\t目录\t1'}
local function compare(op,v,input,query)
 local c=run(0,op,v,input,query,0);local r=run(1,op,v,input,query,0);assert(vim.deep_equal(c,r),vim.inspect({op,v,input,query,c,r}));rows[#rows+1]={op,v,input:gsub('.',function(x)return string.format('%02x',x:byte())end),query,c}
end
for v=0,63 do for _,input in ipairs(inputs)do compare(0,v,input,'alpha')end end
for v=0,31 do for _,op in ipairs({1,2})do for _,input in ipairs({'','broken\n','alpha\tfile\t1\nalpha\tfile\t1\nbeta\tother\t2\n','!_TAG_FILE_SORTED\t0\t/x/\n!_TAG_FILE_ENCODING\tlatin1\t/x/\nalpha\tfile\t1\n','alpha\tfile\t1;"\tuser_data:'..string.rep('x',150)..'\nbeta\tother\t2\n'})do compare(op,v,input,'^a')end end end
for _,v in ipairs({64,72,128,136,256,272})do for _,op in ipairs({1,2})do compare(op,v,'alpha\tfile\t1\nalpha\tfile\t1\nbeta\tother\t2\n','^a')end end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
