local ffi=require('ffi')
ffi.cdef[[
int get_arglist_exp(char *,int *,char ***,bool);
void set_arglist(char *);
void FreeWild(int,char **);
extern int emsg_silent;
extern bool got_int;
]]
local C,rows=ffi.C,{}
vim.o.hidden=true
vim.o.wildignore='*.bak'
vim.fn.mkdir('dir','p')
for _,file in ipairs({'a.txt','b.txt','c.bak','space file','dir/in.txt','back`tick'}) do
  vim.fn.writefile({},file)
end
C.emsg_silent=C.emsg_silent+1
local function expand(s,ignore)
  local src=ffi.new('char[?]',#s+1,s)
  local n,files=ffi.new('int[1]',0),ffi.new('char **[1]')
  local ret=C.get_arglist_exp(src,n,files,ignore)
  local names={}
  for i=0,n[0]-1 do names[#names+1]=ffi.string(files[0][i]) end
  local bytes={}
  for i=0,#s do bytes[#bytes+1]=tonumber(src[i]) end
  rows[#rows+1]={'expand',s,ignore,ret,names,bytes}
  C.FreeWild(n[0],files[0])
end
for _,s in ipairs({'', 'a.txt  b.txt', 'a.txt\tb.txt','a.txt\nb.txt','a.txt\vb.txt', '  a.txt ',
                  '*.txt *.bak', 'a* c*', 'dir/* no-match', [[space\ file back\`tick]], 'dir/',
                  [[`=join(["a.txt","b.txt"], "\n")`]], [[trailing\]], 'multibyte-한글'}) do
  for _,ignore in ipairs({false,true}) do expand(s,ignore) end
end
local function action(cmd)
  vim.v.errmsg=''
  local ok,err=pcall(vim.cmd,cmd)
  rows[#rows+1]={cmd,ok,tostring(err):match('E%d+') or '',vim.v.errmsg:match('E%d+') or '',
                 vim.fn.argv(),vim.fn.argidx()}
end
C.set_arglist(ffi.new('char[?]',12,'a.txt b.txt'))
for _,cmd in ipairs({'args a.txt b.txt dir/in.txt','argadd c.bak missing',
                     '0argadd space\\ file a.txt','argdelete *.txt', 'argdelete unmatched-pattern',
                     'set fileignorecase', 'argdelete SPACE*','argdelete missing',
                     'set nofileignorecase','edit space\\ file','argadd','last',
                     'argadd a.txt a.txt b.txt','argdelete a.* b.*','%argdelete','enew','argadd'}) do action(cmd) end
C.emsg_silent=C.emsg_silent-1
vim.fn.writefile({vim.json.encode(rows)}, assert(vim.env.REOVIM_REPORT))
