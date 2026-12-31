local ffi=require('ffi')
ffi.cdef[[
char *vim_tempname(void);
char *vim_gettempdir(void);
void vim_deltempdir(void);
extern void *vim_tempdir_dp;
void xfree(void *);
]]
local C,uv,rows=ffi.C,vim.uv,{}
local function dir()
 local p=C.vim_gettempdir();return p~=nil and ffi.string(p) or nil
end
local function file()
 local p=C.vim_tempname()
 if p==nil then return nil end
 local path=ffi.string(p);C.xfree(p);return path
end
local orig=dir()
local has_lock=pcall(function() return C.vim_tempdir_dp end)
local function lock_state(expected)
 if has_lock then
  local opened=C.vim_tempdir_dp~=nil
  assert(opened==expected)
  rows[#rows+1]={'lock',opened}
 end
end
local previous
for round=1,3 do
 local base=dir()
 lock_state(true)
 rows[#rows+1]={'dir',round,base==dir(),base:sub(-1):match('[/\\]')~=nil,vim.fn.isdirectory(base)}
 for i=1,6 do
  local p=file()
  local n=tonumber(vim.fs.basename(p))
  rows[#rows+1]={'name',round,i,p:sub(1,#base)==base,vim.fn.getftype(p),previous==nil or n==previous+1}
  previous=n
  assert(uv.fs_mkdir(p,448))
  vim.fn.writefile({'temporary'},p..'/child')
 end
 C.vim_deltempdir()
 lock_state(false)
 rows[#rows+1]={'deleted',round,vim.fn.isdirectory(base),vim.fn.isdirectory(orig)}
end
C.vim_deltempdir()
for round=1,2 do
 local old=dir()
 local first=file()
 assert(uv.fs_rmdir(old))
 local new=dir()
 rows[#rows+1]={'lost',round,old~=new,vim.fn.isdirectory(old),vim.fn.isdirectory(new),file()~=first}
end
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
