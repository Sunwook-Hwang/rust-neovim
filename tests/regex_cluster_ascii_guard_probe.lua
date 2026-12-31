-- Actual initialized production scanners, not a C semantics model.
local ffi=require('ffi')
ffi.cdef[[
void *_dyld_get_image_header(unsigned int);
char *skip_regexp_ex(char *,int,int,char **,int *,int *);
void *mmap(void *,size_t,int,int,int,long);
int mprotect(void *,size_t,int);
int munmap(void *,size_t);
int getpagesize(void);
char *reovim_skip_anyof(char *,const void *);
extern const unsigned char reovim_regex_host[1];
]]
local is_c=vim.env.SCAN_VARIANT=='C'
local anyof
if is_c then
 local header=ffi.cast('uintptr_t',ffi.C._dyld_get_image_header(0))
 assert(header~=0)
 local c_anyof=ffi.cast('char *(*)(char *)',header+assert(tonumber(vim.env.SCAN_C_OFFSET)))
 anyof=function(p)return c_anyof(p)end
else
 anyof=function(p)return ffi.C.reovim_skip_anyof(p,ffi.C.reovim_regex_host)end
end
local cases={
 {'empty',''}, {'ascii1','a]'}, {'ascii8','abcdefgh]'}, {'ascii256',string.rep('abcdefg',37)..']'},
 {'caret_range','^a-z]'}, {'leading_close',']a]'}, {'dash_range','a-z0-9]'},
 {'escape',[[\n\t\]\-\^\x41\u0041]]..']'}, {'trailing_escape','a'..'\\'},
 {'class1','[:alpha:]]'}, {'class19','[:alnum:][:alpha:][:blank:][:digit:][:punct:][:space:][:upper:][:xdigit:]]'},
 {'class_invalid','[:aaaaaaaaaaaaaaaaaaaa:]]'}, {'equi','[=é=]]'}, {'coll','[.é.]]'},
 {'unicode','한글🙂é]'}, {'combining','áb̧]'}, {'ascii_unicode','a한b]'},
 {'unicode_long',string.rep('한글🙂éa ',24)..']'}, {'arabic','لَا]'},
 {'invalid_utf8',string.char(0xc0)..'a]'}, {'truncated_utf8',string.char(0xc2)},
}
local rows={};local iterations=tonumber(vim.env.SCAN_ITERATIONS)or 20000
for _,literal in ipairs({false,true})do
 vim.o.cpoptions=literal and'aABceFs_l'or'aABceFs_'
 for _,arabic in ipairs({false,true})do
  vim.o.arabicshape=arabic;vim.o.termbidi=false
  -- Initialize the production cpo state before standalone bracket traversal.
  local empty=ffi.new('char[1]');ffi.C.skip_regexp_ex(empty,47,1,nil,nil,nil)
  for _,case in ipairs(cases)do
   for _,kind in ipairs({'skip_anyof','skip_regexp_ex'})do
    local text=kind=='skip_anyof'and case[2]or'['..case[2]..'/tail'
    local page=ffi.C.getpagesize()
    for length=0,#text do
     local mapping=ffi.C.mmap(nil,2*page,3,0x1002,-1,0)
     assert(ffi.cast('intptr_t',mapping)~=-1)
     local memory=ffi.cast('char *',mapping);assert(ffi.C.mprotect(memory+page,page,0)==0)
     local buf=memory+page-length-1;ffi.copy(buf,text,length);buf[length]=0
     local result=kind=='skip_anyof'and anyof(buf)or ffi.C.skip_regexp_ex(buf,47,1,nil,nil,nil)
     local offset=tonumber(result-buf);assert(offset>=0 and offset<=length,case[1]..':'..kind..':'..length)
     rows[#rows+1]={case=case[1],function_name=kind,literal=literal,arabic=arabic,prefix=length,offset=offset}
     assert(ffi.C.munmap(mapping,2*page)==0)
    end
   end
  end
 end
end
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
