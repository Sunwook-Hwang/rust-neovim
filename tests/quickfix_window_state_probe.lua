local ffi=require('ffi')
ffi.cdef[[typedef struct QfSetObj QfSetObj;typedef struct{char*data;size_t size;}QfSetString;typedef struct{size_t size,capacity;QfSetObj*items;}QfSetArray;struct QfSetObj{int type;union{bool boolean;int64_t integer;double floating;QfSetString string;QfSetArray array;void*dict[3];int luaref;}data;};typedef struct{QfSetString key;QfSetObj value;}QfSetPair;typedef struct{size_t size,capacity;QfSetPair*items;}QfSetDictionary;QfSetArray reovim_qf_window_state_fixture(int,int,int,const char*,int);void api_free_array(QfSetArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'))
local function object(o)
 if o.type==0 then return vim.NIL elseif o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size):gsub('.',function(x)return string.format('%02x',x:byte())end)elseif o.type==6 then local d={};local ptr=ffi.cast('QfSetDictionary*',o.data.dict);for i=0,tonumber(ptr.size)-1 do local item=ptr.items[i];d[ffi.string(item.key.data,item.key.size)]=object(item.value)end;return d elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,op,variant,json,action)
 local log=assert(io.open(os.getenv('REOVIM_PROGRESS'),'w'));log:write(vim.inspect({rust,op,variant,json,action}));log:close()
 local a=lib.reovim_qf_window_state_fixture(rust,op,variant,json,action);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)
local records={};vim.fn.setqflist({{bufnr=1,lnum=1,text='fixture'}});vim.cmd('copen')
local requests={{},{items={}},{items={{bufnr=1,lnum=2,text='item',user_data={nested={1,2}}}}},{what={title='updated',context={nested=true}}},{items={{text='x'}},what={title='invalid'}},{seed={items={{bufnr=1,lnum=2,text='seed',user_data={nested={1,2}}}},context={nested={3,4}}},what={idx=1}}}
for _,variant in ipairs({0,1,2,3,4,5,7,11,19,32,33,35,51,64,65,67,75,128,129,131,160,161})do
 for op=0,6 do
  for _,what in ipairs(requests)do
   for _,action in ipairs({32,97,114,117,102})do
    local json=vim.json.encode(what);if json=='[]'then json='{}'end
    local a=run(0,op,variant,json,action);local b=run(1,op,variant,json,action)
    assert(vim.deep_equal(a,b),vim.inspect({op=op,variant=variant,what=what,action=action,c=a,rust=b}));records[#records+1]={op,variant,json,action,b}
   end
  end
 end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(records));f:close();vim.cmd('qa!')
