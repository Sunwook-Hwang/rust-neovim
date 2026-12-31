local ffi=require('ffi')
ffi.cdef[[
extern char IObuff[];
extern void *curbuf;
void add_quoted_fname(char *,size_t,void *,const char *);
bool msg_add_fileformat(int);
void msg_add_lines(int,int,int64_t);
void filemess(void *,const char *,const char *);
]]
local C,rows=ffi.C,{}
for _,name in ipairs({'','a',vim.env.HOME..'/doc','not home','src/文.c',[[a "b"]]}) do
 for _,cap in ipairs({5,6,8,17,32,128}) do
   local buf=ffi.new('char[?]',cap)
   C.add_quoted_fname(buf,cap,nil,name)
   rows[#rows+1]={'quoted',name:gsub(vim.env.HOME,'<home>'),cap,ffi.string(buf)}
 end
end
for _,n in ipairs({0,1,2,3,9,-1}) do
 ffi.copy(C.IObuff,'prefix',7)
 rows[#rows+1]={'format',n,C.msg_add_fileformat(n),ffi.string(C.IObuff)}
end
for _,short in ipairs({'','l','O','a'}) do
 vim.o.shortmess=short
 for _,space in ipairs({0,1}) do
  for _,lines in ipairs({0,1,2,999}) do
   for _,bytes in ipairs({0,1,2,123456789}) do
    ffi.copy(C.IObuff,'prefix',7)
    C.msg_add_lines(space,lines,bytes)
    rows[#rows+1]={'count',short,space,lines,bytes,ffi.string(C.IObuff)}
   end
  end
 end
end
vim.fn.writefile({'hello','world'},'summary')
vim.cmd('edit summary')
for _,msg in ipairs({'',' reading',' done'}) do
 C.filemess(C.curbuf,'summary',msg)
 rows[#rows+1]={'filemess',msg,ffi.string(C.IObuff)}
end
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
