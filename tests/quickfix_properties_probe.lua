local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_qf_properties_fixture(int,int,int,const char*,const char*);void api_free_array(AutoCmdArray);]]
ffi.cdef[[typedef struct{AutoCmdString key;AutoCmdObj value;}AutoCmdPair;typedef struct{size_t size,capacity;AutoCmdPair*items;}AutoCmdDictionary;]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'))
local function object(o)
 if o.type==0 then return vim.NIL elseif o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size):gsub(".",function(x)return string.format("%02x",x:byte())end)elseif o.type==6 then local d={};local ptr=ffi.cast('AutoCmdDictionary*',o.data.dict);for i=0,tonumber(ptr.size)-1 do local item=ptr.items[i];d[ffi.string(item.key.data,item.key.size)]=object(item.value)end;return d elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,op,variant,json,collision)
 local log=assert(io.open(os.getenv("REOVIM_PROGRESS"),"w"));log:write(vim.inspect({rust,op,variant,json,collision}));log:close()
 local a=lib.reovim_qf_properties_fixture(rust,op,variant,json,collision);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)

local records={}
vim.fn.setqflist({{bufnr=vim.api.nvim_get_current_buf(),lnum=1,text='fixture'}});vim.cmd('copen')
local requests={{},{all=1},{title=1},{items=1},{context=1},{quickfixtextfunc=1},{all=1,nr=0},{all=1,nr=1},{all=1,nr='$'},{all=1,nr=-1},{all=1,nr='invalid'},{all=1,id=101},{all=1,id=0},{all=1,id=-1},{all=1,id='bad'},{all=1,idx=-1},{all=1,idx=2},{all=1,idx='bad'},{all=1,qfbufnr=1,filewinid=1}}
local line_requests={{lines={}},{lines={'demo.c:1:message','invalid'},efm='%f:%l:%m'},{lines={'text'},efm='%q'},{lines={'text'},efm=7},{lines='bad'}}
for _,variant in ipairs({0,1,2,4,5,8,9,16,17,32,64,65,128,129})do
 for op=0,14 do
  local inputs=(op==14)and line_requests or(op==0 or op==1 or op==2)and requests or{{all=1}}
  for _,what in ipairs(inputs)do
   for _,collision in ipairs({'','title','items','context','idx','quickfixtextfunc'})do
    local json=vim.json.encode(what);if json=='[]'then json='{}'end
    local a=run(0,op,variant,json,collision);local b=run(1,op,variant,json,collision)
    assert(vim.deep_equal(a,b),vim.inspect({op=op,variant=variant,what=what,collision=collision,c=a,rust=b}))
    records[#records+1]={op,variant,json,collision,b}
   end
  end
 end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(records));f:close();vim.cmd('qa!')
