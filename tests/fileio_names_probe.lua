local ffi=require('ffi')
ffi.cdef[[
char *modname(const char *,const char *,bool);
void xfree(void *);
void shorten_fnames(int);
void forward_slash(char *);
void reovim_fileio_forward_slash(char *);
void reference_forward(char *,int (*)(const char *));
int path_with_url(const char *);
bool is_dev_fd_file(const char *);
]]
local C,rows=ffi.C,{}
local function hex(s) return (s:gsub('.',function(c)return ('%02x'):format(c:byte())end)) end
local cwd=vim.fn.getcwd()
for _,name in ipairs({'','__','a','.', '.x','/','//','a/b','/foo','a/b/','sub//long',('x'):rep(300),'a/'..('文'):rep(150),'a/'..('\255'):rep(260)}) do
 for _,ext in ipairs({'','.','~','.bak','ext'}) do
  for _,dot in ipairs({true,false}) do
   local p=C.modname(name,ext,dot)
   local v=ffi.string(p)
   if name=='//' and ext=='' and not dot then assert(v=='//v',hex(v)) end
   if v:sub(1,#cwd)==cwd then v='<cwd>'..v:sub(#cwd+1) end
   rows[#rows+1]={'modname',hex(name),ext,dot,hex(v)}
   C.xfree(p)
  end
 end
end
local have_fd,dev_fd=pcall(function() return C.is_dev_fd_file end)
if have_fd then
 for _,s in ipairs({'','/dev/fd/','/dev/fd/0','/dev/fd/1','/dev/fd/2','/dev/fd/3','/dev/fd/00','/dev/fd/-1','/dev/fd/333','/dev/fd/4x','/proc/self/fd/3'}) do
  rows[#rows+1]={'fd',s,dev_fd(s)}
 end
end
local forward,reference
if ffi.os=='Windows' then
 forward=C.forward_slash
elseif vim.env.REOVIM_FORWARD_REF then
 reference=ffi.load(vim.env.REOVIM_FORWARD_REF)
 forward=function(s) reference.reference_forward(s,C.path_with_url) end
elseif vim.env.REOVIM_FORWARD_RUST then
 forward=C.reovim_fileio_forward_slash
end
if forward then
 for _,s in ipairs({[[a\b]],[[C:\x\y]],[[https://host/a\b]],[[ftp:\\host\file]],[[\\server\share]],'file',''}) do
  local name=ffi.new('char[?]',#s+1,s)
  forward(name)
  rows[#rows+1]={'slashes',s,ffi.string(name)}
 end
end
vim.o.hidden=true
vim.fn.mkdir('name/a','p');vim.fn.mkdir('name/b','p')
for _,f in ipairs({'name/a/file','name/b/other','name/main'}) do vim.fn.writefile({},f);vim.cmd('edit '..f) end
vim.cmd('enew');vim.bo.buftype='nofile';vim.cmd('file scratch')
for _,path in ipairs({'name','a','../b','../..'}) do
 vim.cmd('cd '..path)
 for _,force in ipairs({0,1}) do
  C.shorten_fnames(force)
  local names={}
  for _,buf in ipairs(vim.api.nvim_list_bufs()) do
   local name=vim.fn.bufname(buf)
   if name:sub(1,#cwd)==cwd then name='<cwd>'..name:sub(#cwd+1) end
   names[#names+1]=name
  end
  rows[#rows+1]={'shorten',path,force,names}
 end
end
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
