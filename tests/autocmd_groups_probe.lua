local ffi=require('ffi')
ffi.cdef[[typedef struct AutoGroupObj AutoGroupObj;typedef struct{char*data;size_t size;}AutoGroupString;typedef struct{size_t size,capacity;AutoGroupObj*items;}AutoGroupArray;struct AutoGroupObj{int type;union{bool boolean;int64_t integer;double floating;AutoGroupString string;AutoGroupArray array;void*dict[3];int luaref;}data;};AutoGroupArray reovim_autocmd_groups_fixture(int,int,const char*,int,int);int reovim_autocmd_groups_native_layout(void);void api_free_array(AutoGroupArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_autocmd_groups_native_layout()==1)
local function object(o)
 if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size)elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,op,input,number,variant)
 vim.o.fileignorecase=variant%2==1;vim.v.errmsg='';vim.v.warningmsg='';local a=lib.reovim_autocmd_groups_fixture(rust,op,input,number,variant);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);t[#t+1]=vim.v.errmsg;t[#t+1]=vim.v.warningmsg;return t
end
local rows={};local function test(op,input,number,variant)local c=run(0,op,input,number,variant);local r=run(1,op,input,number,variant);assert(vim.deep_equal(c,r),vim.inspect({op,input,number,variant,c,r}));rows[#rows+1]={op,input or false,number,variant,c}end
for _,op in ipairs({0,1,3,4,10,11,12})do for _,input in ipairs({'group1','group2','group3','αβ','space group','new','Group1','','group1  x','group1|echo',' group1','group10'})do for variant=0,5 do if op~=10 or variant%2==1 or input=="group1" or input=="group2" or input=="group3" or input=="space group" or input=="group10" then test(op,input,variant%3+1,variant)end end end end
for _,op in ipairs({0,1,3,10,11,12})do for variant=0,5 do test(op,nil,1,variant)end end
for _,op in ipairs({2,7,8,9})do for _,index in ipairs({-4,-3,-1,0,1,2,3,4,5,10,11,12,13,20,100,144,145,160})do for variant=0,5 do test(op,'',index,variant) end end end
for _,input in ipairs({'BufEnter','bufenter','BufEnter,BufLeave','BufEnter,Unknown','*','* ','*x','*|echo','','|echo','BufEnter x','BufEnter\t*.c','Unknown','αβ'})do for variant=0,5 do test(5,input,0,variant)end end
for _,input in ipairs({'group1','group2','αβ','unknown','BufEnter','BufLeave','BufEnter#*.c','BufEnter#file.txt','BufEnter#<buffer>','BufEnter#<BUFFER>','group1#BufEnter','group2#BufEnter#*.c','group1#BufEnter#file.txt','group3#BufEnter#<buffer>','group1#Unknown','group1#BufEnter,Unknown','group1##','','#','BufEnter#','BufEnter#*.C'})do for variant=0,5 do test(6,input,0,variant)end end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
