jit.off() -- FFI calls reenter Lua callbacks; keep the shared driver interpreted.
local ffi=require('ffi')
ffi.cdef[[extern void *curbuf;char *ml_get_buf(void*,int);int ml_get_buf_len(void*,int);int ml_replace(int,char*,bool);void ml_add_deleted_len_buf(void*,char*,intptr_t);size_t ml_flush_deleted_bytes(void*,size_t*,size_t*);bool buf_updates_active(void*);void buf_updates_send_changes(void*,int,int64_t,int64_t);void buf_updates_send_splice(void*,int,int,int64_t,int,int,int64_t,int,int,int64_t);void buf_updates_changedtick(void*);]]
vim.bo.swapfile=false;local rows={};local count=10000
for _,active in ipairs({false,true})do
 local calls=0
 if active then assert(vim.api.nvim_buf_attach(0,false,{utf_sizes=true,on_lines=function()calls=calls+1 end,on_bytes=function()calls=calls+1 end,on_changedtick=function()calls=calls+1 end}))end
 for _,text in ipairs({'','abc',string.rep('abc',100),string.rep('abc',5000),'한🙂é',string.rep('한🙂é',100)})do
  vim.api.nvim_buf_set_lines(0,0,-1,true,{text,'tail'});local b=ffi.C.curbuf;local s=ffi.new('char[?]',#text+1,text);local points=ffi.new('size_t[1]');local units=ffi.new('size_t[1]');local sum=0
  local ops={
   {'ml_get_buf',function()sum=sum+ffi.C.ml_get_buf(b,1)[0]end},
   {'ml_get_buf_len',function()sum=sum+ffi.C.ml_get_buf_len(b,1)end},
   {'ml_replace',function()assert(ffi.C.ml_replace(1,s,true)==1)end},
   {'ml_add_deleted_len_buf/flush',function()ffi.C.ml_add_deleted_len_buf(b,s,-1);sum=sum+tonumber(ffi.C.ml_flush_deleted_bytes(b,points,units))end},
   {'ml_deleted_prefix_0',function()ffi.C.ml_add_deleted_len_buf(b,s,0);sum=sum+tonumber(ffi.C.ml_flush_deleted_bytes(b,points,units))end},
   {'ml_deleted_prefix_3',function()ffi.C.ml_add_deleted_len_buf(b,s,3);sum=sum+tonumber(ffi.C.ml_flush_deleted_bytes(b,points,units))end},
   {'ml_deleted_prefix_16',function()ffi.C.ml_add_deleted_len_buf(b,s,16);sum=sum+tonumber(ffi.C.ml_flush_deleted_bytes(b,points,units))end},
   {'buf_updates_active',function()sum=sum+(ffi.C.buf_updates_active(b)and 1 or 0)end},
   {'buf_updates_send_changes',function()ffi.C.buf_updates_send_changes(b,1,1,1)end},
   {'buf_updates_send_splice',function()ffi.C.buf_updates_send_splice(b,0,0,0,0,0,0,0,0,0)end},
   {'buf_updates_changedtick',function()ffi.C.buf_updates_changedtick(b)end}}
  for _,op in ipairs(ops)do
   for _=1,5 do op[2]()end
   local t=vim.uv.hrtime();for _=1,count do op[2]()end
   rows[#rows+1]={function_name=op[1],active=active,bytes=#text,text=text,ns=(vim.uv.hrtime()-t)/count}
  end
  assert(ffi.string(ffi.C.ml_get_buf(b,1))==text)
 end
 if active then assert(calls>0)end
end
for _,x in ipairs(rows)do x.text=nil end
io.write(vim.json.encode(rows))
