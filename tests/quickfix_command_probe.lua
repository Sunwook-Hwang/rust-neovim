local ffi=require('ffi')
ffi.cdef[[typedef struct QfSetObj QfSetObj;typedef struct{char*data;size_t size;}QfSetString;typedef struct{size_t size,capacity;QfSetObj*items;}QfSetArray;struct QfSetObj{int type;union{bool boolean;int64_t integer;double floating;QfSetString string;QfSetArray array;void*dict[3];int luaref;}data;};typedef struct{QfSetString key;QfSetObj value;}QfSetPair;typedef struct{size_t size,capacity;QfSetPair*items;}QfSetDictionary;QfSetArray reovim_qf_command_fixture(int,int,int,int,int,const char*,const char*);void reovim_qf_command_ids(int*);void api_free_array(QfSetArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'))
local function object(o)
 if o.type==0 then return vim.NIL elseif o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size):gsub('.',function(x)return string.format('%02x',x:byte())end)elseif o.type==6 then local d={};local ptr=ffi.cast('QfSetDictionary*',o.data.dict);for i=0,tonumber(ptr.size)-1 do local item=ptr.items[i];d[ffi.string(item.key.data,item.key.size)]=object(item.value)end;return d elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local count=0;vim.fn.setqflist({{bufnr=1,lnum=1,text='seed'}});vim.cmd('copen');local ids=ffi.new('int[8]');lib.reovim_qf_command_ids(ids)
local function run(rust,op,v,n,cmd,json,argjson)
 local log=assert(io.open(os.getenv("REOVIM_PROGRESS"),"w"));log:write(vim.inspect({rust,op,v,n,cmd,json,argjson}));log:close()
 local a=lib.reovim_qf_command_fixture(rust,op,v,n,cmd,json,argjson);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)
local entries={ {},{{bufnr=1,lnum=2,type='W',text='valid'},{text='invalid'},{bufnr=1,lnum=3,text='same file'},{filename='other.c',lnum=4,text='other file'},{bufnr=1,lnum=5,text='nonconsecutive file'}} }
local requests={ {},{vim.empty_dict()},{123},{'invalid'},{false},{vim.NIL},{ {},' '},{ {},'r',vim.empty_dict()},{ {},'a',{items={{bufnr=1,lnum=3,text='append'}}}},{ {},'aa'},{ {},123},{ {},'r',{1,2}},{ {},'f'}, {0},{0,vim.empty_dict()},{999999,vim.empty_dict()},{0,{},'r',{items={{text='invalid'}}}} }
-- Lua table notation for an invalid list-valued third argument.
requests[12]={{},'r',{1,2}}
for _,v in ipairs({0,1,2,3,4,5,7,8,9,16,17,512,513,2048,2049,4096,4097})do
 for op=0,18 do for _,n in ipairs({0,1,3,7})do for _,list in ipairs(entries)do
  local request=requests[op%#requests+1];if op==6 or op==7 or(op>=8 and op<=11)then request=requests[n%#requests+1]end;if op==8 or op==10 then local input={v%2==0 and 0 or 999999};for _,value in ipairs(request)do input[#input+1]=value end;request=input end;if op==15 then request={string.rep('command ',n*100)}end
  local json=vim.json.encode(list);local argjson=vim.json.encode(request)
  local cmd=tonumber(ids[(n+v)%8]);local a=run(0,op,v,n,cmd,json,argjson);local b=run(1,op,v,n,cmd,json,argjson);assert(vim.deep_equal(a,b),vim.inspect({op=op,v=v,n=n,cmd=cmd,list=list,args=request,c=a,rust=b}));count=count+1
 end end end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode({cases=count}));f:close();vim.cmd('qa!')
