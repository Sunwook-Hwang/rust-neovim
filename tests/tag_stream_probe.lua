local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_tag_stream_fixture(int,int,int,const char*,const char*,const char*,const char*,const char*);int reovim_tag_stream_native_layout(void);void api_free_array(AutoCmdArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_tag_stream_native_layout()==1)
local function object(o)
 if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size):gsub(".",function(x)return string.format("%02x",x:byte())end)elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,op,v,input,filename,languages,wanted,buffer)
 local a=lib.reovim_tag_stream_fixture(rust,op,v,input,filename,languages,wanted,buffer);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)
local rows={}
local function compare(op,v,input,file,langs,wanted,buffer)
 local c=run(0,op,v,input,file,langs,wanted,buffer);local r=run(1,op,v,input,file,langs,wanted,buffer);assert(vim.deep_equal(c,r),vim.inspect({op,v,input,file,langs,wanted,buffer,c,r}));rows[#rows+1]={op,v,input:gsub('.',function(x)return string.format('%02x',x:byte())end),file,langs,wanted,buffer,c}
end
for v=0,63 do
 for _,op in ipairs({0,1,5})do compare(op,v,'pattern','tags','en,de','','')end
 for _,input in ipairs({'','!','!abc','!_TAG_','!_TAG_FILE_SORTED\t0','!_TAG_FILE_SORTED\t1','!_TAG_FILE_SORTED\t2','!_TAG_FILE_SORTED\t','!_TAG_FILE_ENCODING\tlatin1\tcomment','!_TAG_FILE_ENCODING\tutf-8\n','!_TAG_FILE_ENCODING\t\255','alpha\tfile\t1'})do for _,op in ipairs({3,4})do compare(op,v,input,'tags','en,de','','')end end
 for _,input in ipairs({'','alpha\n',' \n\t\nalpha\nβ\nlast','a\r\nb\r\n','alpha\n'..string.rep('z',200)..'\nlast'})do compare(6,v,input,'tags','en,de','','')end
 for _,input in ipairs({'','abc','a\233\255','\255\254','目录'})do compare(7,v,input,'tags','en,de','','')end
end
for v=0,15 do for _,file in ipairs({'tags','tags-en','tags-de','x-ja','a-fr','x-EN'})do for _,langs in ipairs({'','en','de,en','ja,fr,en','zz,'})do for _,wanted in ipairs({'','en','DE'})do for _,buffer in ipairs({'','help.txt','help.dex','help.jax'})do compare(2,v,'unused',file,langs,wanted,buffer)end end end end end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
