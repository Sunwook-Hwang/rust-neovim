local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_tag_match_fixture(int,int,int,const char*,const char*);int reovim_tag_match_native_layout(void);void api_free_array(AutoCmdArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_tag_match_native_layout()==1)
local function object(o)
 if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size):gsub(".",function(x)return string.format("%02x",x:byte())end)elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,op,variant,input,right,count)
 local a=lib.reovim_tag_match_fixture(rust,op,variant,input,right);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)
local rows={}
for v=0,63 do for op=0,1 do for _,input in ipairs({'','broken','alpha\tfile\t1','ALPHA\tfile\t1','alphabet\tfile','βeta\tfile\t1','a\255\tfile\t1','zeta\tfile\t1'})do for _,query in ipairs({'','alpha','ALPHA','^a','β','[','pha'})do
 local c=run(0,op,v,input,query,0);local r=run(1,op,v,input,query,0);assert(vim.deep_equal(c,r),vim.inspect({op,v,input,query,c,r}));rows[#rows+1]={op,v,input:gsub('.',function(x)return string.format('%02x',x:byte())end),query,c}
end end end
local c=run(0,2,v,'','',0);local r=run(1,2,v,'','',0);assert(vim.deep_equal(c,r),vim.inspect({2,v,c,r}));rows[#rows+1]={2,v,c}
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
