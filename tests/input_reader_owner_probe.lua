-- Bounded typeahead calls exercise borrowed grapheme state and Lua on_key ownership.
jit.off()
local ffi=require('ffi')
ffi.cdef[[void flush_buffers(int);int ins_typebuf(char *,int,int,bool,bool);int vpeekc(void);int vgetc(void);extern int State,no_mapping;]]
local rows={}
local function clear()ffi.C.flush_buffers(1);ffi.C.State=1;ffi.C.no_mapping=0 end
local function insert(s)assert(ffi.C.ins_typebuf(ffi.new('char[?]',#s+1,s),0,0,true,false)~=0)end
for _,shape in ipairs({false,true})do for _,bidi in ipairs({false,true})do
 vim.o.arabicshape=shape;vim.o.termbidi=bidi
 for _,key in ipairs({'é','é́','界','🙂','لا','ا'})do
  clear();vim.keymap.set('n',key,'Q',{nowait=true});insert(key)
  rows[#rows+1]={'mapping',key,shape,bidi,ffi.C.vpeekc(),ffi.C.vgetc()}
  vim.keymap.del('n',key)
 end
end end
local seen={};local ns=vim.api.nvim_create_namespace('reader_owner_contract')
vim.on_key(function(key,typed)seen[#seen+1]={key,typed}end,ns)
for _,key in ipairs({'a','界','🙂','é'})do
 clear();insert(key);rows[#rows+1]={'on_key',key,ffi.C.vgetc(),seen[#seen]}
end
vim.on_key(nil,ns)
for _,options in ipairs({{}, {number=true}, {number=false}, {cursor=false}, {number='invalid'}})do
 clear();insert('a')
 local ok,value=pcall(vim.fn.getchar,0,options)
 rows[#rows+1]={'getchar',options,ok,tostring(value)}
end
clear();io.stdout:write(vim.json.encode(rows))
