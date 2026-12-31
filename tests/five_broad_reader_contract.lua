-- Actual typeahead mapping owner: ASCII, composing suffix and expression reentry.
jit.off(true,true)
local ffi=require('ffi')
ffi.cdef[[void flush_buffers(int);int ins_typebuf(char *,int,int,bool,bool);int vpeekc(void);int vgetc(void);extern int State,no_mapping;]]
local rows={}
local function reset()
 ffi.C.flush_buffers(1);ffi.C.State=1;ffi.C.no_mapping=0
 vim.o.langmap='';vim.o.arabicshape=false;vim.o.termbidi=false
end
for _,key in ipairs({'a','aa','á','á̂','é','é́','界','🙂','لا'})do
 reset();vim.keymap.set('n',key,'Q',{nowait=true})
 local input=ffi.new('char[?]',#key+1,key)
 assert(ffi.C.ins_typebuf(input,0,0,true,false)~=0)
 rows[#rows+1]={'mapping',key,ffi.C.vpeekc(),ffi.C.vgetc()}
 vim.keymap.del('n',key)
end
reset()
local calls=0
vim.keymap.set('n','zz',function()
 calls=calls+1;vim.keymap.del('n','zz');vim.keymap.set('n','yy','R',{nowait=true})
 return 'Q'
end,{expr=true,nowait=true})
assert(ffi.C.ins_typebuf(ffi.new('char[3]','zz'),0,0,true,false)~=0)
rows[#rows+1]={'expression-deletes-owner',ffi.C.vpeekc(),ffi.C.vgetc(),calls}
assert(calls==1)
vim.keymap.del('n','yy');reset()
io.stdout:write(vim.json.encode(rows));vim.cmd('qa!')
