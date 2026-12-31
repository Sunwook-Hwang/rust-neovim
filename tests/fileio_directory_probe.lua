local ffi=require('ffi')
ffi.cdef[[
typedef struct {int len,max,item,grow;void *data;} RviDirectoryArray;
typedef int64_t (*RviDirectoryCheck)(void *,const char *);
int readdir_core(RviDirectoryArray *,const char *,void *,RviDirectoryCheck);
int delete_recursive(const char *);
void ga_clear_strings(RviDirectoryArray *);
]]
local C,rows,uv=ffi.C,{},vim.uv
vim.fn.mkdir('empty');vim.fn.mkdir('root/sub/deep','p')
for _,name in ipairs({'b','A','!','arg,','δ','z'}) do vim.fn.writefile({},'root/'..name) end
vim.fn.writefile({},'root/sub/deep/child')
local links=uv.fs_symlink('../..','root/sub/deep/loop') ~= nil
for _,path in ipairs({'empty','no-such-dir','root','root/sub','root/sub/deep','root/b'}) do
 for _,mode in ipairs({'all','none','some','stop','stop-first'}) do
  local seen={}
  local cb
  if mode~='all' then cb=ffi.cast('RviDirectoryCheck',function(_,p)
    local s=ffi.string(p);seen[#seen+1]=s
    if mode=='stop-first' or (mode=='stop' and #seen==2) then return -1 end
    return ((mode=='some' and s~='A') or mode=='stop') and 1 or 0
  end) end
  local g=ffi.new('RviDirectoryArray[1]')
  local code=C.readdir_core(g,path,nil,cb)
  local names,p={},ffi.cast('char **',g[0].data)
  for i=0,g[0].len-1 do names[#names+1]=ffi.string(p[i]) end
  rows[#rows+1]={path,mode,code,seen,names}
  C.ga_clear_strings(g)
  if cb then cb:free() end
 end
end
for _,path in ipairs({'missing','empty','empty','root/sub/deep/loop','root/sub','root'}) do
 rows[#rows+1]={'delete',path,C.delete_recursive(path),vim.fn.isdirectory('root'),vim.fn.filereadable('root/b'),links}
end
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
