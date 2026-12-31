local ffi=require('ffi')
ffi.cdef[[
typedef struct { int len, maxlen, itemsize, growsize; void *data; } ArgArray;
typedef struct { ArgArray entries; int refs, id; } ArgList;
typedef struct { char *name; int number; } ArgEntry;
extern ArgList global_alist;
void alist_expand(int *,int);
void alist_slash_adjust(void);
void alist_set(ArgList *,int,char **,int,int *,int);
void *xmalloc(size_t);
char *xstrdup(const char *);
]]
local C,rows=ffi.C,{}
local function set(patterns)
  local p=ffi.cast('char **',C.xmalloc(#patterns*ffi.sizeof('char *')))
  for i,v in ipairs(patterns) do p[i-1]=C.xstrdup(v) end
  C.alist_set(C.global_alist,#patterns,p,0,nil,0)
end
local function record(label)
  local l=C.global_alist
  local a=ffi.cast('ArgEntry *',l.entries.data)
  local names={}
  for i=0,l.entries.len-1 do names[#names+1]={ffi.string(a[i].name),a[i].number} end
  rows[#rows+1]={label,names,vim.o.suffixes,vim.fn.arglistid()}
end
vim.o.hidden=true
vim.o.suffixes='.txt,.bak'
vim.fn.mkdir('sub','p')
for _,f in ipairs({'b.txt','a.bak','a.txt','sub/nested.txt'}) do vim.fn.writefile({},f) end
set({'*.txt','*.bak','sub','missing'})
record('before expansion')
C.alist_expand(nil,0)
record('expanded all')
set({'a.*','*.missing'})
local previous=vim.fn.bufadd('oldname')
C.alist_expand(ffi.new('int[1]',previous),1)
record('renamed buffer')
set({})
C.alist_expand(nil,0)
record('empty')
set({'dir_A','dir_B','url-slot-with-space','tick-slot-extra','unicode-slot-extra'})
vim.cmd('arglocal')
vim.cmd('tab split')
-- Inject both separator spellings after alist_set has normalized new entries.
local e=ffi.cast('ArgEntry *',C.global_alist.entries.data)
ffi.copy(e[0].name,[[x\y]]..'\0',4)
ffi.copy(e[1].name,'q/r\0',4)
for i,s in ipairs({ [[http://h\p]], [[`a\b`]], [[é\word]] }) do ffi.copy(e[i+1].name,s..'\0',#s+1) end
record('before adjustment')
if vim.fn.exists('+shellslash')==1 then vim.o.shellslash=true end
C.alist_slash_adjust()
record('adjusted')
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
