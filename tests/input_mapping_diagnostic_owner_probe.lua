-- Mapping diagnostics/options/FILE writer contracts without editor key loop.
local ffi=require('ffi');jit.off()
ffi.cdef[[void *tmpfile(void);int makemap(void *,void *);int fflush(void *);long ftell(void *);int fseek(void *,long,int);size_t fread(void *,size_t,size_t,void *);int fclose(void *);]]
local rows={}
local function record(label,fn)
 vim.v.errmsg='';local ok,value=pcall(fn);rows[#rows+1]={label,ok,tostring(value),vim.v.errmsg}
end
for _,format in ipairs({'unix','dos','mac'})do for _,display in ipairs({'','uhex'})do
 vim.bo.fileformat=format;vim.o.display=display
 for _,option in ipairs({'a','a;','a;bc','🙂;a','a;🙂','x;😀','한;🙂','\r;','a,b;','abc;def','a;;','\n;'})do
  record(format..':'..display..':'..option,function()vim.o.langmap=option;return vim.o.langmap end)
 end
end end
vim.o.langmap='';vim.o.display='';vim.bo.fileformat='unix'
for _,keyword in ipairs({'@,48-57,_,192-255','@,48-57,_,-'})do
 vim.bo.iskeyword=keyword
 for _,left in ipairs({'abc','a-b','한🙂','x y'})do record('abbrev:'..keyword..left,function()return vim.fn.execute('inoreabbrev '..left..' text')end)end
end
vim.keymap.set('n','zzowned','owned',{desc='mapping owner'})
record('unique mapping',function()return vim.fn.execute('nnoremap <unique> zzowned other')end)
record('unique abbreviation',function()vim.cmd('inoreabbrev owned text');return vim.fn.execute('inoreabbrev <unique> owned other')end)
record('missing mapping',function()return vim.fn.execute('nunmap missing_owner')end)
record('invalid mode',function()return vim.fn.mapset({mode='?',lhs='x',lhsraw='x',rhs='y'})end)
for _,field in ipairs({'mode','lhs','lhsraw','rhs','desc'})do
 local map=vim.fn.maparg('zzowned','n',false,true);map[field]=42
 record('numeric dict '..field,function()return vim.fn.mapset(map)end)
end
vim.o.verbose=1;record('verbose list',function()return vim.fn.execute('nmap zzowned')end);vim.o.verbose=0
record('mapping writer',function()
 local file=ffi.C.tmpfile();assert(file~=nil);local ok=ffi.C.makemap(file,nil);ffi.C.fflush(file);local size=tonumber(ffi.C.ftell(file));assert(size>=0);ffi.C.fseek(file,0,0);local bytes=ffi.new('char[?]',size+1);assert(tonumber(ffi.C.fread(bytes,1,size,file))==size);ffi.C.fclose(file);return tostring(ok)..':'..ffi.string(bytes,size)
end)
io.write(vim.json.encode(rows),'\n')
