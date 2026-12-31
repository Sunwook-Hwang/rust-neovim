local ffi=require('ffi')
ffi.cdef[[typedef struct AutoMetaObj AutoMetaObj;typedef struct{char*data;size_t size;}AutoMetaString;typedef struct{size_t size,capacity;AutoMetaObj*items;}AutoMetaArray;struct AutoMetaObj{int type;union{bool boolean;int64_t integer;double floating;AutoMetaString string;AutoMetaArray array;void*dict[3];int luaref;}data;};AutoMetaArray reovim_autocmd_metadata_fixture(int,int,const char*,int,int,int);int reovim_autocmd_metadata_native_layout(void);int reovim_autocmd_fixture_count(void);const char*reovim_autocmd_fixture_name(int);void api_free_array(AutoMetaArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_autocmd_metadata_native_layout()==1)
local function convert(v)if v.type==1 then return v.data.boolean elseif v.type==2 then return tonumber(v.data.integer)elseif v.type==4 then return ffi.string(v.data.string.data,v.data.string.size)else error('unexpected metadata value')end end
local function run(rust,op,input,length,event,variant)
 vim.v.errmsg='';local a=lib.reovim_autocmd_metadata_fixture(rust,op,input,length,event,variant);local r={};for i=0,tonumber(a.size)-1 do r[#r+1]=convert(a.items[i])end;ffi.C.api_free_array(a);r[#r+1]=vim.v.errmsg;return r
end
local rows={};local function test(op,input,length,event,variant)local c=run(0,op,input,length,event,variant);local rust=run(1,op,input,length,event,variant);assert(vim.deep_equal(c,rust),vim.inspect({op,input,length,event,variant,c,rust}));rows[#rows+1]={op,input or false,length,event,variant,c}end
local count=lib.reovim_autocmd_fixture_count()
for event=0,count-1 do
 local name=ffi.string(lib.reovim_autocmd_fixture_name(event))
 for _,case in ipairs({name,name:lower(),name:upper()})do for _,suffix in ipairs({'',',BufEnter','|echo',' trailing','\tmore','x'})do local input=case..suffix;test(0,input,#input,event,0);test(1,input,#input,event,0);test(9,input,#input,event,0)end end
 for _,input in ipairs({'','all','-all','all,-BufEnter','BufEnter,BufLeave','-BufEnter','all,WinEnter,-WinEnter','BufEnter,all','all,-all,all'})do for variant=0,1 do test(3,input,#input,event,variant);test(4,input,#input,event,variant)end end
 test(2,'',0,event,0)
end
for _,input in ipairs({'','Unknown','BufEnter,Unknown','all, BufEnter','-','||','αβ','BufEnter'..string.char(0)..'x'})do test(0,input,#input,0,0);test(1,input,#input,0,0);test(4,input,#input,0,0)end
test(1,nil,0,0,0);test(2,'',0,-1,0);test(2,'',0,count,0)
for _,input in ipairs({',,,*.c,*.h','*.{c,h},next','x\\,y,z','x\\\\,y','}x,y','{x,y','','comma,,,','ά,β'})do test(5,input,#input,0,0)end
for _,input in ipairs({'<buffer>','<buffer=abuf>','<buffer=ABUF>','<buffer=0>','<buffer=2147483648>','<buffer=2147483647>','<buffer=12>','<buffer=-1>','<buffer=>','<buffer=x>','<BUFFER>','buffer','<buffer=0012>'})do for variant=0,4 do test(6,input,#input,0,variant)end end
for _,input in ipairs({'++once command','++once\t\t command','++once','++onceX command','other','++once  ','<nomodeline>  echo','<nomodeline>echo','<nomodeline',''})do for variant=0,1 do test(7,input,#input,0,variant);test(8,input,#input,0,variant)end end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
