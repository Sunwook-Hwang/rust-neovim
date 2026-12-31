local ffi=require('ffi')
ffi.cdef[[
char *file_pat_to_reg_pat(const char *,const char *,char *,int);
bool match_file_pat(const char *,void **,const char *,const char *,const char *,int);
bool match_file_list(const char *,const char *,const char *);
void *vim_regcomp(const char *,int);
void vim_regfree(void *);
void xfree(void *);
extern int emsg_silent;
]]
local C,rows=ffi.C,{}
local function hex(s) return (s:gsub('.',function(c)return ('%02x'):format(c:byte())end)) end
C.emsg_silent=C.emsg_silent+1
for _,s in ipairs({'','*','**','***a','a**','ab**c?d','a.b~.c',[[a\?b]],[[a\,b]],[[a\ b]],[[a\%b]],[[a\#b]],[[a\/b]],[[a\\\{1,2\}]], 'a\\', '*a/b*','{a,b}','{a,{b,c}}','a{','}','{a,b}}','a,b','foo/ü/文','x\255 y','a\t z','a\\\n','a\\?'}) do
  local p=ffi.new('char[?]',#s+1,s)
  for _,mode in ipairs({0,1}) do
    for n=0,#s do
      local dirs=ffi.new('char[1]',9)
      local out=C.file_pat_to_reg_pat(p,p+n,dirs,mode)
      rows[#rows+1]={'prefix',hex(s),mode,n,out~=nil and hex(ffi.string(out)) or '',tonumber(dirs[0])}
      C.xfree(out)
    end
  end
end
for _,ic in ipairs({true,false}) do
  vim.o.fileignorecase=ic
  for _,pat in ipairs({'^foo$','^Foo$','^a/foo$','^/root/a/foo$','/a/','^$','[a-f]','^xx$'}) do
    for _,dirs in ipairs({0,1}) do
      for _,short in ipairs({'a/foo','foo',''}) do
        local prog=ffi.new('void *[1]',C.vim_regcomp(pat,1))
        rows[#rows+1]={'match',ic,pat,dirs,short,C.match_file_pat(pat,nil,'/root/a/foo',short,'foo',dirs),
                        C.match_file_pat(nil,prog,'/root/a/foo',short,'foo',dirs)}
        C.vim_regfree(prog[0])
      end
    end
  end
  for _,list in ipairs({'','*.txt,*.c','a/foo,b/bar','x,foo','{a,b},foo','Foo','*bad*,','a'}) do
    rows[#rows+1]={'list',ic,list,C.match_file_list(list,'a/foo','/root/a/foo')}
  end
end
C.emsg_silent=C.emsg_silent-1
vim.fn.mkdir('patt/a','p')
for _,name in ipairs({'one.c','one.txt','other.C','a/whole.c'}) do vim.fn.writefile({},'patt/'..name) end
for _,ignore in ipairs({'','*.c','*/a/*','*.C,*.txt'}) do
 vim.o.wildignore=ignore
 local files=vim.fn.glob('patt/**/*',false,true)
 table.sort(files)
 rows[#rows+1]={'glob',ignore,files}
end
local hits={}
vim.api.nvim_create_autocmd('User',{pattern={'*.{c,h}','**/abc*'},callback=function(ev) hits[#hits+1]=ev.match end})
for _,name in ipairs({'header.h','file.c','a/abcXX','none','abc'}) do
 vim.api.nvim_exec_autocmds('User',{pattern=name})
end
rows[#rows+1]={'events',hits}
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
