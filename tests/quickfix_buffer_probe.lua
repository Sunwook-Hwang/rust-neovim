local ffi=require('ffi')
ffi.cdef[[typedef struct QfSetObj QfSetObj;typedef struct{char*data;size_t size;}QfSetString;typedef struct{size_t size,capacity;QfSetObj*items;}QfSetArray;struct QfSetObj{int type;union{bool boolean;int64_t integer;double floating;QfSetString string;QfSetArray array;void*dict[3];int luaref;}data;};typedef struct{QfSetString key;QfSetObj value;}QfSetPair;typedef struct{size_t size,capacity;QfSetPair*items;}QfSetDictionary;QfSetArray reovim_qf_buffer_fixture(int,int,int,int,const char*);void api_free_array(QfSetArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'))
local function object(o)
 if o.type==0 then return vim.NIL elseif o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size):gsub('.',function(x)return string.format('%02x',x:byte())end)elseif o.type==6 then local d={};local ptr=ffi.cast('QfSetDictionary*',o.data.dict);for i=0,tonumber(ptr.size)-1 do local item=ptr.items[i];d[ffi.string(item.key.data,item.key.size)]=object(item.value)end;return d elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local count=0;vim.fn.setqflist({{bufnr=1,lnum=1,text='seed'}});vim.cmd('copen')
local function run(rust,op,v,n,json)
 local a=lib.reovim_qf_buffer_fixture(rust,op,v,n,json);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)
local entries={ {},{{bufnr=1,lnum=2,end_lnum=3,col=2,end_col=5,type='W',nr=9,text='text\n  next'},{module='module',pattern='^pattern',text='  message'},{text='   ^^^^'}},{{text='one'},{text='two'},{text='three'}} }
for _,v in ipairs({0,1,2,3,4,5,7,8,9,16,17,32,33,64,65,128,129,256,257,512,513,1024,1025,2064,2065,48,49,272,273,2080,2081})do
 for op=0,5 do for _,n in ipairs({-1,0,1,2,3,5})do for _,list in ipairs(entries)do
  local json=vim.json.encode(list);local a=run(0,op,v,n,json);local b=run(1,op,v,n,json);assert(vim.deep_equal(a,b),vim.inspect({op=op,v=v,n=n,list=list,c=a,rust=b}));count=count+1
 end end end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode({cases=count}));f:close();vim.cmd('qa!')
