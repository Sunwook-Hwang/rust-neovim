local ffi = require('ffi')
ffi.cdef[[
char *find_file_in_path_option(char *, size_t, int, int, char *, int, char *, char *, char **, char **);
char *find_file_in_path(char *, size_t, int, int, char *, char **, char **);
char *find_directory_in_path(char *, size_t, int, char *, char **, char **);
void vim_findfile_cleanup(void *);
void xfree(void *);
void *reovim_file_search_find_file(void *,size_t,int,int,void *,void *,void *,unsigned,void *);
extern char NameBuff[];
extern int emsg_silent;
]]
local C, rows = ffi.C, {}
local tmp, old = vim.fn.tempname(), vim.uv.cwd()
for _, d in ipairs({ 'a/sub', 'b/sub', 'c;semi', 'space dir', 'other' }) do vim.fn.mkdir(tmp .. '/' .. d, 'p') end
assert(vim.uv.chdir(tmp))
local cwd=vim.uv.cwd()
for _, f in ipairs({ 'a/item','b/item','a/sub/ref','b/only','a/extra.h','other/ref',
                    'other/source','space dir/space file','c;semi/item','top','top.suf' }) do vim.fn.writefile({},f) end
vim.env.REOVIM_FILE_SEARCH_DIR='a'
vim.bo.path='a,b'
vim.o.cdpath='a,b'
vim.bo.suffixesadd='.h,.suf'
local function buf(s) return s and ffi.new('char[?]',#s+1,s) or nil end
local function norm(s) return (s:gsub(vim.pesc(cwd),'<cwd>')) end
local function text(p) if p==nil then return false end return norm(ffi.string(p)) end
C.emsg_silent=C.emsg_silent+1
local function run(method,name,option,what,flags,related,repeat_count)
  local file,ctx=ffi.new('char *[1]'),ffi.new('char *[1]')
  local input=buf(name..'!tail')
  local path,suffix,rel=buf(option),buf(vim.bo.suffixesadd),buf(related)
  for i=1,repeat_count do
    ffi.copy(C.NameBuff,'initial\0',8)
    vim.v.errmsg=''
    local found
    if method=='option' then
      found=C.find_file_in_path_option(input,#name,flags,i==1 and 1 or 0,path,what,rel,suffix,file,ctx)
    elseif method=='file' then
      found=C.find_file_in_path(input,#name,flags,i==1 and 1 or 0,rel,file,ctx)
    else
      found=C.find_directory_in_path(input,#name,flags,rel,file,ctx)
    end
    rows[#rows+1]={method,norm(name),option,what,flags,related and norm(related) or false,i,
                   text(found),text(file[0]),ctx[0]~=nil,text(input),text(C.NameBuff),norm(vim.v.errmsg)}
    if found==nil then break end
    C.xfree(found)
  end
  C.xfree(file[0])
  C.vim_findfile_cleanup(ctx[0])
end
for _, search in ipairs({ 'a,b', 'a,b,a', [[space\ dir,c\;semi,b]], ',a/sub', 'a/**,b/**','' }) do
  for what=0,2 do
    for _, name in ipairs({ 'item', 'sub','extra','only','space file','top','absent' }) do
      run('option',name,search,what,1,cwd..'/other/ref',5)
    end
  end
end
for _, name in ipairs({ '', './source','./top','./top.suf','.', '..', cwd..'/a/item','http://files.example/item',
                        '$REOVIM_FILE_SEARCH_DIR/item',[[space\ file]],'item','sub','extra' }) do
  for _, flags in ipairs({0,1,16,17,32,33}) do
    for _, rel in ipairs({cwd..'/other/ref','http://files.example/ref',false}) do
      run('option',name,'a,b',2,flags,rel,4)
    end
  end
  run('file',name,'',2,17,cwd..'/other/ref',3)
  run('dir',name,'',1,1,cwd..'/other/ref',1)
end
-- Repeated calls share the option cursor, even when contexts are interleaved.
local names={buf('item'),buf('only')}
local paths={buf('a,b'),buf('a,b')}
local files={ffi.new('char *[1]'),ffi.new('char *[1]')}
local contexts={ffi.new('char *[1]'),ffi.new('char *[1]')}
for step,index in ipairs({1,2,1,2}) do
  local found=C.find_file_in_path_option(names[index],4,0,step<=2 and 1 or 0,paths[index],0,nil,buf(''),files[index],contexts[index])
  rows[#rows+1]={'interleave',step,index,text(found),contexts[index][0]~=nil}
  C.xfree(found)
end
for i=1,2 do C.xfree(files[i][0]);C.vim_findfile_cleanup(contexts[i][0]) end
if pcall(function()return C.reovim_file_search_find_file end) then
  -- Replacing the option can release the original storage between two results.
  vim.bo.path='a,b'
  local file,ctx=ffi.new('char *[1]'),ffi.new('char *[1]')
  local hit=C.find_file_in_path(names[1],4,0,1,nil,file,ctx)
  assert(text(hit)=='a/item')
  C.xfree(hit)
  vim.bo.path='c;semi'
  hit=C.find_file_in_path(names[1],4,0,0,nil,file,ctx)
  assert(text(hit)=='b/item')
  C.xfree(hit);C.xfree(file[0]);C.vim_findfile_cleanup(ctx[0])
end
C.emsg_silent=C.emsg_silent-1
assert(vim.uv.chdir(old))
vim.fn.delete(tmp,'rf')
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
