local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_tag_search_fixture(int,int,int,const char*,const char*);int reovim_tag_search_native_layout(void);void api_free_array(AutoCmdArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_tag_search_native_layout()==1)
local function object(o)
 if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size):gsub(".",function(x)return string.format("%02x",x:byte())end)elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,op,variant,input,right,count)
 local a=lib.reovim_tag_search_fixture(rust,op,variant,input,right);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)

local root=assert(os.getenv('REOVIM_TAG_FIXTURE'))
vim.cmd('function! TagContract(p,f,i)\nreturn v:null\nendfunction')
vim.o.tags=root..'/tags';vim.o.runtimepath=root..'/runtime1,'..root..'/runtime2';vim.o.helpfile=root..'/fallback/help.txt'
local rows={}
for _,tc in ipairs({'followic','ignore','match','followscs','smart'})do
 vim.o.tagcase=tc
 for _,localcase in ipairs({'','match'})do
  vim.bo.tagcase=localcase
  for _,ic in ipairs({false,true})do for _,scs in ipairs({false,true})do for _,binary in ipairs({false,true})do
   vim.o.ignorecase=ic;vim.o.smartcase=scs;vim.o.tagbsearch=binary
   for v=0,15 do for _,pattern in ipairs({'alpha','ALPHA','^a','[','alpha@de','missing'})do
    vim.o.tagfunc=''
    local c=run(0,0,v,pattern,root..'/a.c');local r=run(1,0,v,pattern,root..'/a.c');assert(vim.deep_equal(c,r),vim.inspect({tc,localcase,ic,scs,binary,v,pattern,c,r}));rows[#rows+1]={tc,localcase,ic,scs,binary,v,pattern,c}
   end end
  end end end
 end
end
for _,tfu in ipairs({'','TagContract'})do vim.o.tagfunc=tfu
 for v=0,95 do for op=0,1 do
  local c=run(0,op,v,'alpha',root..'/a.c');local r=run(1,op,v,'alpha',root..'/a.c');assert(vim.deep_equal(c,r),vim.inspect({tfu,v,op,c,r}));rows[#rows+1]={tfu,v,op,c}
 end end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
