local ffi=require('ffi')
ffi.cdef[[typedef struct QfSetObj QfSetObj;typedef struct{char*data;size_t size;}QfSetString;typedef struct{size_t size,capacity;QfSetObj*items;}QfSetArray;struct QfSetObj{int type;union{bool boolean;int64_t integer;double floating;QfSetString string;QfSetArray array;void*dict[3];int luaref;}data;};typedef struct{QfSetString key;QfSetObj value;}QfSetPair;typedef struct{size_t size,capacity;QfSetPair*items;}QfSetDictionary;QfSetArray reovim_qf_setters_fixture(int,int,int,const char*,int);void api_free_array(QfSetArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'))
local function object(o)
 if o.type==0 then return vim.NIL elseif o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size):gsub('.',function(x)return string.format('%02x',x:byte())end)elseif o.type==6 then local d={};local ptr=ffi.cast('QfSetDictionary*',o.data.dict);for i=0,tonumber(ptr.size)-1 do local item=ptr.items[i];d[ffi.string(item.key.data,item.key.size)]=object(item.value)end;return d elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,op,variant,json,action)
 local log=assert(io.open(os.getenv('REOVIM_PROGRESS'),'w'));log:write(vim.inspect({rust,op,variant,json,action}));log:close()
 local a=lib.reovim_qf_setters_fixture(rust,op,variant,json,action);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)
local records={};vim.fn.setqflist({{bufnr=1,lnum=1,text='fixture'}});vim.cmd('copen');vim.cmd([[function! QfSetterFixture(info)
 return []
endfunction]])
local requests={
 [0]={{},{title='new',items={{bufnr=1,lnum=1,text='one'},{bufnr=1,lnum=4,text='two',user_data={nested={1,2}}}},context={nested=true},idx=2,quickfixtextfunc='QfSetterFixture'},{title=7,context='last'},{items='bad',idx=1},{lines={'demo.c:2:text','invalid'},efm='%f:%l:%m'},{lines={'text'},efm='%q'},{nr=1,title='chosen'},{nr='$',title='last'},{nr=4,title='append'},{id=101,title='id'},{id=-1,title='invalid'},{nr='bad'},{idx='$'},{idx=0},{idx='bad'},{quickfixtextfunc=7}},
 [1]={{},{nr=0},{nr=1},{nr=4},{nr=-1},{nr='$'},{nr='bad'},{nr=4294967297},{id=101},{id=0},{id=-1},{id='bad'}},
 [2]={{},{bufnr=1,lnum=2,text='message'},{bufnr=99999,lnum=3,valid=1,text='bad'},{filename='demo.c',pattern='p',type='W',user_data={a=2}},{bufnr='bad',text=7,lnum=true},{module='m',vcol=-1,nr=3}},
 [3]={{items={}},{items={7,'x',vim.NIL,{bufnr=1,lnum=1,text='one'},{bufnr=1,lnum=5,text='two'}}},{items='bad'}},
 [4]={{lines={}},{lines={'demo.c:2:text'},efm='%f:%l:%m'},{lines='bad'},{lines={'text'},efm=7},{lines={'text'},efm='%q'}},
 [5]={{context=7},{context='text'},{context={nested={1,2}}}},
 [6]={{idx=1},{idx=0},{idx=-1},{idx=2},{idx=9},{idx='$'},{idx='2'},{idx='bad'},{idx={}},{idx=4294967297}},
 [7]={{quickfixtextfunc=''},{quickfixtextfunc='QfSetterFixture'},{quickfixtextfunc=7},{quickfixtextfunc={}}},
 [8]={{title=''},{title='组合'},{title=7}},
 [9]={{},{a=2,b=1,c=1,d=2,e=3,f=4},{a=1,b=2,c=1,d=2},{a=2,b=2,c=1,d=3,e=4,f=2},{a=2,b=2,c=3,d=3,e=0,f=4},{a=2,b=2,c=3,d=3,e=3,f=7}}
}
for _,variant in ipairs({0,1,2,4,5,8,9,16,17,32,64,65,256,257})do
 for op=0,9 do
  -- Direct item/list mutators require an allocated current list.
  if variant%8<4 or op==0 or op==1 or op==9 then
   for _,what in ipairs(requests[op])do
    for _,action in ipairs({32,97,114,117})do
     local json=vim.json.encode(what);if json=='[]'then json='{}'end
     local a=run(0,op,variant,json,action);local b=run(1,op,variant,json,action)
     assert(vim.deep_equal(a,b),vim.inspect({op=op,variant=variant,what=what,action=action,c=a,rust=b}));records[#records+1]={op,variant,json,action,b}
    end
   end
  end
 end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(records));f:close();vim.cmd('qa!')
