local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_tag_enumerate_fixture(int,int,int,const char*,const char*);int reovim_tag_enumerate_native_layout(void);void api_free_array(AutoCmdArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_tag_enumerate_native_layout()==1)
local function object(o)
 if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size):gsub(".",function(x)return string.format("%02x",x:byte())end)elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,op,variant,input,right,count)
 local a=lib.reovim_tag_enumerate_fixture(rust,op,variant,input,right);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)

local root=assert(os.getenv('REOVIM_TAG_FIXTURE'))
local rows={}
local function pair(op,v,input,right)
 local c=run(0,op,v,input,right);local r=run(1,op,v,input,right);assert(vim.deep_equal(c,r),vim.inspect({op,v,input,right,c,r}));rows[#rows+1]={op,v,input,right,c}
end
for v=0,7 do for _,input in ipairs({'','tags','a/../tags','other/tags','目录/tags'})do for _,right in ipairs({'','tags','./tags','a/../tags'})do pair(0,v,input,right)end end end
vim.cmd('edit '..vim.fn.fnameescape(root..'/nested/deep/buf.c'))
for _,rtp in ipairs({'',root..'/runtime1',root..'/runtime1,'..root..'/runtime2',root..'/missing'})do
 vim.o.runtimepath=rtp
 for _,help in ipairs({false,true})do
  vim.bo.buftype=help and 'help' or ''
  for _,hf in ipairs({'',root..'/runtime1/doc/help.txt',root..'/fallback/help.txt','help.txt'})do
   vim.o.helpfile=hf
   for _,tags in ipairs({'','tags','missing,tags','other/tags,tags','./tags ./other/tags','a\\ b/tags','a\\,b/tags','tags;','tags;'..root,'nested/tags;','tags,,,,missing'})do
    for _,localopt in ipairs({false,true})do
     vim.o.tags=tags;vim.bo.tags=localopt and tags or ''
     pair(1,0,tags,hf)
    end
   end
  end
 end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
