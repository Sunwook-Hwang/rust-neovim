local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_search_compiled_fixture(int,const char*,int,int,int,int,int,int,int);void api_free_array(AutoCmdArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'))
local function object(o)
 if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size)elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,pat,line,col,dir,count,options,stop,mode)
 vim.v.errmsg='';vim.v.warningmsg='';local a=lib.reovim_search_compiled_fixture(rust,pat,line,col,dir,count,options,stop,mode);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);t[#t+1]=vim.v.errmsg;t[#t+1]=vim.v.warningmsg;return t
end
jit.off(run,true)
vim.api.nvim_buf_set_lines(0,0,-1,false,{'alpha ALPHA alpha','目录 αΑ','','aaa abab','start alpha','end alpha','é cafe','omega'})
local rows={}
for engine=0,2 do vim.o.regexpengine=engine
 for _,pat in ipairs({'alpha','ALPHA','目录','^','$','a*','a\\+','\\(ab\\)\\1','alpha\\zs','alpha\\ze','start\\_.\\{-}end','\\n\\zs','missing','\\('})do
  for variant=0,7 do
   vim.o.wrapscan=variant%2==1;vim.o.ignorecase=variant%3==1;vim.o.smartcase=variant%3==2;vim.o.cpoptions=variant%2==1 and 'c' or ''
   local line=({0,1,2,4,6,8,1,4})[variant+1];local col=({0,0,6,2,0,0,2147483647,3})[variant+1];local dir=variant%2==0 and 1 or -1;local count=variant%3+1;local options=({0,0x100,0x80,0x1000,0x10,0x400,0x500,0x480})[variant+1];local stop=variant==4 and 5 or 0
   for mode=0,3 do
    local c=run(0,pat,line,col,dir,count,options,stop,mode);local r=run(1,pat,line,col,dir,count,options,stop,mode);assert(vim.deep_equal(c,r),vim.inspect({engine,pat,variant,mode,c,r}));rows[#rows+1]={engine,pat,variant,mode,c}
   end
  end
 end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
