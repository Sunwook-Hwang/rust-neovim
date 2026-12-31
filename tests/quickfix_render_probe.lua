local ffi=require('ffi')
ffi.cdef[[typedef struct QfSetObj QfSetObj;typedef struct{char*data;size_t size;}QfSetString;typedef struct{size_t size,capacity;QfSetObj*items;}QfSetArray;struct QfSetObj{int type;union{bool boolean;int64_t integer;double floating;QfSetString string;QfSetArray array;void*dict[3];int luaref;}data;};typedef struct{QfSetString key;QfSetObj value;}QfSetPair;typedef struct{size_t size,capacity;QfSetPair*items;}QfSetDictionary;QfSetArray reovim_qf_render_fixture(int,int,int,int,int,int,int,int,int,const char*,const char*);void api_free_array(QfSetArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'))
local function object(o)
 if o.type==0 then return vim.NIL elseif o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size):gsub('.',function(x)return string.format('%02x',x:byte())end)elseif o.type==6 then local d={};local ptr=ffi.cast('QfSetDictionary*',o.data.dict);for i=0,tonumber(ptr.size)-1 do local item=ptr.items[i];d[ffi.string(item.key.data,item.key.size)]=object(item.value)end;return d elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local count=0
vim.cmd([[function QfRenderList(info)
 let g:qf_render_seen=copy(a:info)
 return ['custom',17,{'value':'nested'}]
endfunction
function QfRenderNumber(info)
 let g:qf_render_seen=copy(a:info)
 return 123
endfunction
function QfRenderNull(info)
 let g:qf_render_seen=copy(a:info)
 return v:null
endfunction]])
local function run(rust,op,variant,kind,n,line,last,col,endcol,text,callback)
 local a=lib.reovim_qf_render_fixture(rust,op,variant,kind,n,line,last,col,endcol,text,callback or '');local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)
local function check(...)
 local a=run(0,...);local ca=vim.g.qf_render_seen;local b=run(1,...);assert(vim.deep_equal(a,b),vim.inspect({args={...},c=a,rust=b}));assert(vim.deep_equal(ca,vim.g.qf_render_seen));count=count+1
end
for op=0,1 do for _,n in ipairs({0,1,17,255,256,999,1000,1001,2000})do check(op,0,0,n,0,0,0,0,'')end end
local texts={'','plain','  indent','\n  next','before\n\n\t  after','trail\n \t','\r\v\f\n\r next','UTF组合 é','\255\128\n\t\254',string.rep('x',1001)}
for _,s in ipairs(texts)do check(2,0,0,0,0,0,0,0,s)end
for _,line in ipairs({-2147483648,-1,0,1,2147483647})do for _,last in ipairs({-1,0,1,2147483647})do for _,col in ipairs({-1,0,1,2147483647})do for _,endcol in ipairs({-1,0,1,2147483647})do check(3,0,0,0,line,last,col,endcol,'')end end end end
for _,c in ipairs({-2147483648,-128,-1,0,1,65,69,73,78,87,101,105,110,119,128,255,256,257,2147483647})do for _,n in ipairs({-2147483648,-1,0,1,9,10,99,100,999,2147483647})do check(4,0,c,n,0,0,0,0,'')end end
for _,v in ipairs({0,1,2,4,8,16,32,64,128,256,512,1024,2048,4096,6,66,132,516,4100})do for _,c in ipairs({0,1,69,87,-1})do for _,line in ipairs({-1,0,2})do for _,s in ipairs(texts)do check(5,v,c,9,line,4,2,5,s)end end end end
for _,v in ipairs({0,1,2,3})do for _,cb in ipairs({'','QfRenderList','QfRenderNumber','QfRenderNull'})do for _,line in ipairs({-2147483648,0,1,2147483647})do check(6,v,0,0,line,2147483647,0,0,'',cb)end end end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode({cases=count}));f:close();vim.cmd('qa!')
