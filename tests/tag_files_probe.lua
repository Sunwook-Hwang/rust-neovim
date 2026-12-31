local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_tag_files_fixture(int,int,int,const char*,const char*,const char*);int reovim_tag_files_layout(void);void api_free_array(AutoCmdArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_tag_files_layout()==1)
local function object(o)
 if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size)elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,op,variant,input,right,count)
 local a=lib.reovim_tag_files_fixture(rust,op,variant,input,right,count);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)
local rows={}
local directory=vim.fn.tempname();vim.fn.mkdir(directory,'p');vim.fn.writefile({'file'},directory..'/file.c');vim.env.REOVIM_TAG_FILES=directory..'/file.c'
for op=0,4 do for variant=0,15 do for _,input in ipairs({'file','src/a/../file','目录/file','/tmp/file','http://example/file','$REOVIM_TAG_FILES','`echo blocked`','missing-no-match-*',directory..'/*.c',string.rep('a',1200)})do for _,tagfile in ipairs({'tags','fixture/tags','fixture/a/../tags'})do
 local c=run(0,op,variant,input,tagfile,'fixture/file');local r=run(1,op,variant,input,tagfile,'fixture/file');assert(vim.deep_equal(c,r),vim.inspect({op,variant,input,tagfile,c,r}));rows[#rows+1]={op,variant,input,tagfile,c}
end end end end
vim.fn.delete(directory,'rf')
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
